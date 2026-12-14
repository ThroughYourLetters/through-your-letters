# Engineering guide

Start with the [README](../README.md) for local setup. See
[CONTRIBUTING.md](../CONTRIBUTING.md) for code guidelines and validation commands.

## Repository layout

| Path                                              | Contents                                               |
| ------------------------------------------------- | ------------------------------------------------------ |
| `apps/web`                                        | React application, admin interface, and service worker |
| `apps/api/src/presentation/http`                  | Axum routes, request extraction, and HTTP errors       |
| `apps/api/src/domain` | Domain types and repository contracts                |
| `apps/api/src/infrastructure`                     | PostgreSQL repositories, Redis, storage, email, and ML |
| `apps/api/src/workers`                            | Background processing                                  |
| `apps/api/migrations`, `apps/api/.sqlx`           | Database migrations and SQLx query metadata            |
| `packages`                                        | Shared frontend types, validation, utilities, and UI   |
| `scripts`                                         | Toolchain checks and browser regression checks         |
| `.github/workflows`                               | CI and deployment automation                           |

## Toolchains and locked builds

Rust commands run from `apps/api` use its `rust-toolchain.toml` pin, including
rustfmt and Clippy. `Cargo.toml` declares the same tested compiler as `rust-version`.
Keep this file inside the API build context so the existing Render Docker setup
continues to work. Running `cargo --manifest-path apps/api/Cargo.toml` from the
repository root does not select that directory's rustup override; change directory
first or explicitly select the pinned toolchain.

`.nvmrc` selects an exact Node 24 LTS release for development and CI. Docker uses
the same release. Vercel manages its own patch rollout, so `engines.node` selects
`24.x` rather than requiring that host to provide the newest upstream patch.
The pnpm engine range accepts compatible version 11 releases; development, CI,
Vercel, and Docker use the exact `packageManager` pin through Corepack.
See [Vercel's Node version contract](https://vercel.com/docs/functions/runtimes/node-js/node-js-versions).
CI enables Corepack after selecting Node, and Vercel invokes Corepack explicitly
instead of inferring a pnpm version from the lockfile. Use frozen pnpm installs
and `--locked` Cargo commands. The SQLx CLI is fixed to 0.8.6 with its
published dependency lockfile, matching the application's SQLx 0.8 metadata.

Run `pnpm check:toolchains` after changing a version. CI uses this check to select
Rust and rejects mismatches between toolchain files, package engines, and Docker
builder tags. Update each matching pin together. Major pnpm and application
dependency upgrades are reviewed separately from compiler/runtime upgrades.

ONNX compatibility also depends on its native runtime. The current `ort`
2.0.0-rc.11 binding uses ONNX Runtime 1.23.2. Compiler validation must include the
matching library and `cargo run --locked --example onnx_smoke`, which runs an
inference with the shipped model and a generated image. It checks compatibility,
not recognition accuracy. Disabling ML alone does not verify native compatibility.
Cargo uses dynamic loading and never downloads the native runtime. The Linux
installer at `apps/api/scripts/install-onnx-runtime.sh` verifies official x86_64
and aarch64 CPU archives against pinned SHA-256 digests. CI and the API Dockerfile
use this same installer. Local enabled-ML runs need `ORT_DYLIB_PATH` set to the
installed library; the API image sets it to its bundled 1.23.2 library.

## Accounts and privacy

Password hashing and verification share a bounded blocking pool per API process.
The bundled `passwords` limits allow two submitted jobs, a ten-second processing
deadline, verification inputs up to 1,024 bytes, and stored bcrypt costs up to 14.
Saturation or a processing timeout returns 503. Cancellation cannot interrupt a
running bcrypt call; its slot remains occupied until the call exits. These limits
bound CPU work without blocking async request threads.

Registration and password resets require at least eight Unicode characters and
at most 72 UTF-8 bytes, checked before hashing. Existing hashes retain bcrypt's
legacy verification behavior, including passwords longer than 72
bytes, within the configured verification input limit. Password-bearing JSON
requests accept at most 16 KiB and allow ten seconds to read the body; oversized
bodies return 413 and slow bodies return 408. The complete `TTL_LIMITS_FILE`
override must include the `passwords` section from `config/runtime.json`.

Uploads and local ML share one blocking image worker per API process. The bundled
`images` limits admit two uploads at a time, cap each compressed image at 20 MiB,
and reject decoded images above 32 million pixels, 16,384 pixels on either side,
or 128 MiB of output pixels. Decoder allocation limits are applied as well;
codec implementations may use additional working memory. Existing image formats,
1,200-pixel primary images, and 400-pixel thumbnails are preserved. Both outputs
are encoded before storage writes begin.

Multipart uploads allow 16 fields and 8 KiB per text field. Streaming reads enforce
these limits even without Content-Length; duplicate images and malformed text are
rejected. Image work has a 60-second deadline, uploads have a 120-second deadline,
and ClamAV has a ten-second deadline with a 1 KiB NUL-terminated reply limit.
Saturation or a processing deadline returns 503; oversized uploads return 413.
Cancelled CPU work retains its worker slot until it exits. Upload timeouts can
leave a committed upload or stored objects; storage reconciliation and upload
idempotency are tracked in #22.

Analysis downloads enforce the compressed image limit before decoding or external
OCR calls. Provider response bodies are limited to 1 MiB, and ONNX runs with one
inference thread and model input dimensions no larger than 1,024 pixels. Larger
images are reduced to at most 1,200 pixels before local palette and style loops.
Complete `TTL_LIMITS_FILE` overrides must include the `images` section.

Upload clients can send a nonzero UUID in `Idempotency-Key`. Keep the same key
when retrying the same normalized image, contributor, postal code, description,
and city. Matching retries return the original upload ID and current status.
Changed content returns 409; deleting the upload leaves a 409 tombstone so a
retry cannot recreate it. Keys are scoped to an account, with a separate anonymous
scope, and account deletion removes that account's keys. Requests without a key
retain the existing duplicate-image behavior.

The request key commits with the upload, ownership, and analysis job. The web
client keeps keys for online retries and persists them in IndexedDB before
offline replay, including older account-owned records. Replays preserve blobs
when a response is lost. Tracked upload attempts recover unreferenced objects
when storage succeeds before a database conflict. A failed or ambiguous COMMIT
must never trigger blind object deletion.

Deleting an upload queues its image URLs in the same PostgreSQL transaction.
The cleanup worker deletes objects after commit, checks all remaining image
references, and accepts only this storage provider's UUID-named application keys.
Admin deletion also commits its notification and audit entry with the deletion;
each successful deletion invalidates public caches.

The `storage` limits poll every 30 seconds, lease one object for 90 seconds, and
allow 60 seconds for deletion. Storage errors retry with backoff from five seconds
to one hour. Worker crashes leave claims recoverable after lease expiry, and
expired workers cannot acknowledge replacement claims. Unrecognized URLs remain
in `storage_cleanup` with state `failed` for review. Shared image references defer
cleanup until all referencing uploads are removed. Complete `TTL_LIMITS_FILE`
overrides must include the `storage` section.

Every new upload records both planned object URLs before writing to R2. Its
five-minute attempt lease must outlive the HTTP upload deadline. The source
transaction locks that attempt and commits its state with the upload, ownership,
job, and request key. Expired or reconciled attempts cannot commit. A lost COMMIT
acknowledgement therefore preserves any successfully committed upload and files.

Orphan reconciliation runs every five minutes in batches of 100. Expired attempts
queue both objects for cleanup and remain as tombstones. Repeat sweeps back off
from five minutes to 30 days, catching storage writes that finish after an earlier
cleanup pass. Committed attempts are excluded, and the cleanup worker independently
checks live image references. Earlier untracked orphans require a storage inventory;
this protocol covers uploads registered after its deployment.

Offline replay starts after account hydration or sign-in and when connectivity
returns. A Web Lock coordinates tabs for each backend, mode, and account; queued
lock requests use the account's abort signal, so switching accounts cancels them.
Closing the active tab releases its lock and lets another tab continue with the
persisted request key. Calls within a tab share one replay, and only its initiating
caller reports the synced count. Browsers without Web Locks retain this local
coordination and rely on the API request keys to prevent duplicate uploads.

Password resets and account deletion revoke existing user sessions. Protected
requests check the account's current session version and active state.

Deleting an account removes its identity, recovery tokens, notifications, and
private collections. Public uploads and public collections remain under
`Anonymous`; comments retain their place in the thread with `[deleted]` text.
Uploader IPs and internal report reasons are excluded from public upload JSON.

Public discovery, related uploads, and counts include only approved uploads from
discoverable regions. The `discoverable_letterings` view defines this policy.
`readable_letterings(requester)` also allows owners to preview their own hidden
uploads. Every upload in a revisit must be readable by the caller. Collection
items and their counts use public discovery visibility, including owner views.
The anonymous live feed sends events only for discoverable uploads.

Administrators review hidden uploads through the protected admin routes. An admin
token does not grant access to user routes. These rules govern API disclosure;
previously obtained public R2/CDN image URLs are not revoked by hiding an upload.

## Client addresses and abuse controls

Render provides the production API's reverse proxy. Its ingress passes through
Cloudflare and Render load balancers, so the TCP peer is normally a proxy rather
than the visitor. See [Render's client-IP guidance](https://render.com/articles/how-render-handles-ddos-attacks).

The existing deployment needs no additional reverse proxy or proxy allowlist.
When Render sets `RENDER=true` and `RENDER_SERVICE_TYPE=web`, the API automatically
uses `CF-Connecting-IP`, which Cloudflare replaces with the address connecting to
its edge. See [Render's platform variables](https://render.com/docs/environment-variables)
and [Cloudflare's header contract](https://developers.cloudflare.com/fundamentals/reference/http-headers/#cf-connecting-ip).
Caller-supplied `X-Forwarded-For`, `X-Real-IP`, `True-Client-IP`, and `Forwarded`
never override that address. Missing edge headers (for example, health probes)
use the TCP peer; duplicate or malformed edge addresses return 400. There is no
fallback to a caller-controlled forwarding chain.

This mode trusts Render's public ingress and services in the same workspace's
private network. Internal callers must not copy an untrusted `CF-Connecting-IP`
header into a request to the API. An additional upstream CDN or frontend rewrite
is identified by its connection to Render; do not use its unverified forwarding
headers to recover an earlier visitor. Outside Render, vendor headers are ignored.

For other deployments, `TRUSTED_PROXY_CIDRS` accepts verified ingress proxy networks
and defaults to no trusted networks. Only a trusted TCP peer can supply `X-Forwarded-For`;
the API walks that chain from the right and stops at the first untrusted address.
It validates every address and bounds the chain with `security.max_forwarded_hops`.
Malformed trusted headers return 400. IPv4-mapped addresses use canonical IPv4
identities. Do not trust all Internet addresses or use Render's outbound IP list
as an ingress allowlist. The same resolved address is used for limits, likes, and
stored uploader/comment IPs in either mode.

The nginx container and Vite development proxy are alternative edge entrypoints.
They replace caller-supplied forwarded addresses with their socket peer address.
Trust their actual backend-facing peer addresses only when using those paths.
Adding another proxy in front requires reviewing that proxy's trust boundary too.
Email links always use the configured `APP_BASE_URL`, never request Host headers.

Protected actions return 429 when their quota is exhausted and 503 when Redis
cannot enforce it. Registration, login, recovery, password reset, admin login,
uploads, comments, and reports never proceed after a limiter failure. Public reads
remain available without Redis. Zero upload limits are rejected at startup.

The `security` runtime policy defines request counts, window lengths, and bounded
Redis connection/response timeouts. Include it in complete runtime overrides.
Windows start with the first counted attempt; rejected attempts do not extend
them. Comments and reports are limited by account and upload, so changing IPs
does not reset those quotas. These rules use one shared reconnecting connection,
atomic Lua operations, and no idle polling. After five minutes without a protected
request, the next request opens a fresh connection before claiming quota. Redis
retains the counters across connections. A lost reply fails the request because
repeating the claim could count it twice. Upstash bills EVAL plus each
redis.call/redis.pcall it executes. AUTH, HELLO, RESET, PING, SELECT, QUIT, INFO,
CONFIG, and COMMAND are excluded; TLS handshakes are not Redis commands. Other
connection setup commands still need to be included in the measured usage.

Set provider usage alerts at 35,000 monthly commands (the allowance less the
15,000-command reserve) and 45,000 commands. Also alert when the remaining
allowance divided by days left falls below the recent daily burn rate. Include
every replica, reconnect, authenticated connection, and Lua operation in that
measurement. A local Redis command count does not establish Upstash billing.

`Redis Command Budget` checks Upstash's monthly usage API hourly without sending
Redis commands or requiring Prod Pack. Create an expiring **Read Only** Developer
API key in Upstash Account settings. Store it as the repository Actions secret
`UPSTASH_API_KEY`, store the account email as `UPSTASH_EMAIL`, and set the Actions
variable `UPSTASH_DATABASE_ID` to the production database ID. The key can read
account resource metadata; it is distinct from a database REST token. Rotate it
before expiration. Never use a Read/Write key for this check.

The check uses `redis_budget` from the bundled runtime policy. It fails at the
allowance less the reserve (35,000), at 90% of the allowance (45,000), or when
today's count repeated on each remaining UTC calendar day would exceed the
allowance. Today's partial count makes that projection a lower bound rather
than an extrapolation of a brief traffic spike. Missing credentials, invalid
totals, and provider failures also fail the job. Enable GitHub Actions workflow
failure email notifications for this repository, then dispatch the workflow and
verify its summary. A green run verifies the query; alert delivery still needs
an observed failure notification. The provider's 500,000-command Free-tier limit
does not change the application's 50,000-command budget.

The API's `total_monthly_requests` is the monthly meter. Do not substitute Redis
INFO's lifetime counters, add the deprecated script counter, or assume a console
preview chart is live production data. Reconcile this meter against the provider
console and an isolated representative workload before declaring the budget
validated. See [Upstash billing](https://upstash.com/docs/redis/overall/billing)
and [database statistics](https://upstash.com/docs/devops/developer-api/redis/get_database_stats).

The hourly workflow also checks public readiness and sends one deliberately
invalid admin login to verify the complete Redis limiter path. A rejected login
(403) or a caller quota response (429 with Retry-After) proves the limiter is
responding; a backend failure (503) fails the workflow. The probe uses a random
address under `example.invalid` and creates no account or session. Only the public
GET is retried. The protected POST is sent once because an uncertain response may
already have consumed a quota slot. With the default 15-minute window, hourly
checks consume at most five script commands each, about 3,720 commands in a
31-day month, plus connection setup. Include them in the 15,000-command reserve.

## Upload locations

Postal lookups provide approximate area coordinates, not a photo's exact position.
Failed lookups save the upload with no coordinates and a reason; these uploads
remain in the gallery but do not appear on the map. Upload responses include
`location_source` and an optional `location_warning`.

Uploads may include a multipart `location` field containing JSON with `latitude`,
`longitude`, `place_name`, and `accuracy_m`. Coordinates must be finite and within
geographic bounds. Names contain 1..200 characters. Accuracy is an estimated
radius of 1..1,000,000 metres, or `null` when unknown. Chosen pins use the
`contributor_pin` source and skip postal lookup. They remain approximate.
Upload retries compare these fields along with the image and other metadata.

`GET /api/v1/places?q=...&country_code=...` searches after an explicit user action;
it must not be used for autocomplete. It shares the PostgreSQL geocoding cache
and provider rate gate, and has a separate per-client `security.place_search`
quota. `pages.places` defaults to five suggestions with a maximum of ten.
Complete runtime overrides must include both policies. Missing abuse protection
returns 503 for searches while ordinary public reads remain available.

Owners correct an existing pin with `PATCH /api/v1/me/letterings/{id}` and
`{"location":{"action":"set","point":{...}}}` using the same point fields.
`{"location":{"action":"clear"}}` removes it. Edits lock the account and upload,
save location history atomically, and refresh map data. A chosen pin in the same
request takes precedence over postal-code invalidation.

Contribute > Choose photo location supports explicit place search, map clicks,
dragging the marker, and keyboard panning followed by Use map centre. Device
location only centres the picker; contributors must select and confirm a point.
The confirmed point applies to the remaining photos in the batch and survives
Save for later and replay. My uploads > Edit can correct or remove a location;
changes take effect only after Save. Place names and confirmed points are public.
Accuracy is the contributor's estimate and stays unknown unless they choose one.

Changing an upload's postal code clears its coordinates and marks its location
for review. Other metadata edits preserve the location. Postal edits and reviewed
corrections lock the same upload, so they cannot leave stale coordinates verified.
Existing correction evidence and metadata history remain available.

Existing coordinates are marked `legacy_unverified`. Their values are preserved
until reviewed. Map popups and upload details show the location's accuracy.

### Map density

The map draws a continuous heat layer over the tiles. Colours show relative upload
density in the current view. Postal areas and contributor pins remain approximate. Unverified,
unresolved, and polar locations outside Web Mercator are counted separately.

The map and gallery share approval, region, script, and style filters. Viewport
requests aggregate uploads into stable Web Mercator cells. Cells grow when needed
to stay within `map.max_cells`; responses indicate any truncation. Date-line views
use two longitude ranges. Hotspot photos use bounded pages and an ID cursor.

The `map` section in [runtime.json](../apps/api/config/runtime.json) controls cell
size, query timeout, request debounce, query retention, heat radius, blur, and the
zoom level for individual pins. Include it in custom runtime policies. Rebuild the
web app after changing these settings. `heat_saturation_count` sets a lower bound
for the colour scale, so a lone upload does not appear as a busy hotspot.

Density and location counts use the bounded public memory cache, with no Redis
commands. Each map query has a database statement timeout. Upload and moderation
writes advance a committed PostgreSQL revision shared by all replicas. Map and
gallery requests verify that revision before using a cached response.

### Repairing existing coordinates

Open **Admin > Locations** to review unresolved and unverified uploads. Read the
linked geographic source and enter its city, country code, postal code, and
coordinates. Use a postal authority or a map source you have checked.

Preview shows the current and proposed coordinates without changing the upload.
Confirm the evidence before approving. The API checks coordinate bounds and that
the source's city, country, and postal code match the upload. The reviewer checks
the coordinates against the source; matching names alone do not verify geography.
Mismatched city or postal details must be resolved before a coordinate repair.

Approvals save coordinates, source evidence, reviewer, and previous values in one
transaction. Changed uploads require a fresh preview. Retrying the same approval
returns its saved result. Corrected uploads leave the report; refresh it to resume
reviewing the remaining records. Enable **Show resolved uploads** to revisit earlier corrections. History remains
available through the admin history endpoint after upload deletion.
Postal corrections remain approximate and do not become GPS positions.

`location_repairs.max_evidence_bytes` limits the combined source text per correction.
Include this section in complete runtime configuration overrides.

## Configuration and caching

`database` bounds the connection pool, connection acquisition, SQL statements,
lock waits, and idle transactions. Defaults are 20 connections, 5 seconds to
acquire one, 10 seconds per statement, 2 seconds per lock wait, and 15 seconds
idle in a transaction. Migrations run through a separate one-connection pool
with a 5-minute statement deadline; those session settings never enter the
request pool. Pool sessions apply these budgets after connection URL options.

`http` keeps ordinary JSON at 2 MiB and authentication/account actions at 16 KiB.
Both have a 10-second body-read deadline. Multipart uploads retain their separate
image and field budgets. Oversized JSON returns 413; an unfinished body returns
408. The same section sets the WebSocket broadcast capacity and CORS cache age.

`auth` sets user, admin, verification, and reset token lifetimes in seconds.
Defaults remain 7 days, 24 hours, 24 hours, and 1 hour. `workers` sets approval
age, polling, batch size, and analytics polling. Existing `DATABASE_MAX_CONNECTIONS`
and `PENDING_AUTO_APPROVE_*` environment values override the corresponding JSON
budgets before validation. Unknown policy fields and malformed typed environment
values fail startup rather than selecting a default. Secrets remain environment-only and configuration Debug
output excludes them. Complete overrides must include `database`, `http`, `auth`,
and `workers` from the current policy file.

From `apps/api`, run `psql "$DATABASE_URL" -X -f scripts/explain-public-lists.sql`
to collect read-only query plans with execution times and buffer counts. The script
covers gallery counts and pages, both search configurations, postal coverage,
collections, and pending moderation. Use `-v search='Lantern Works'`,
`-v city_id='<uuid>'`, or `-v collection_id='<uuid>'` to choose representative cases.
Its session uses a 30-second statement limit and a one-second lock wait limit.

[runtime.json](../apps/api/config/runtime.json) defines cache capacity and TTL,
queue waits and retries, page sizes, frontend cache settings, and the Redis
command budget. It contains no credentials. The API rejects unknown fields and
invalid combinations. `TTL_LIMITS_FILE` replaces the complete backend policy at
startup. Set the same `TTL_LIMITS_FILE` when building the frontend; relative paths
are resolved from `apps/web`. Without it, Vite uses the checked-in policy. Invalid
browser budgets fail the build. Only browser settings and numeric page/image
budgets enter the bundle. Rebuild after changing them. The web Docker build accepts
`--build-arg TTL_LIMITS_FILE=../api/config/release.json` for a policy placed in
`apps/api/config` before building.

`pages` sets each list's default and maximum: account lists, search, discovery,
collection items, moderation, cities, regions, activity, events, jobs, markers,
and coverage. Each entry requires `1 <= default_limit <= max_limit` and retains
its existing safety ceiling. `gallery` separately controls gallery pages. Complete
policy overrides must include `pages`. The frontend uses these budgets for its
requests and page-size choices. Browser query retries are limited to 0..5, stale
data to one day, image cache entries to 10,000, and image cache age to one year.
Browser requests stop after `web.request_timeout_ms` (40 seconds by default),
including response body reads. Uploads use their separate image upload deadline.
The browser request budget must exceed the city-import deadline by one second.
Search debounce and saved-upload refresh intervals also live under `web`.

`city_services` limits each provider request to 3 seconds and each city import to
30 seconds, including lookups, optional enrichment, and database writes. At most
five imported cities receive Wikipedia summaries; set `max_enrichments` to zero
to disable them. Provider bodies are limited to 1 MiB and redirects are rejected.
A total deadline returns the completed batch counts with a failure; refresh the
city list before retrying. `pages.city_discovery` defaults to 50 results with the
provider's 50-result ceiling; `pages.capitals` defaults to 200 with a 500-result
ceiling. HTTPS provider URLs cannot contain credentials, queries, or fragments.

`summaries` bounds unpaginated leaderboard, neighborhood, city-neighborhood, and
related-photo responses, with defaults of 50, 200, 200, and 6 records. Full runtime
overrides must include `city_services`, `summaries`, and both new page policies.

Paginated lists reject out-of-range limits and negative offsets with HTTP 400.
`pagination.max_offset` defaults to 10,000 and caps offset-based requests.
Unique ID tie-breakers keep equal timestamps deterministic; offset pages still
reflect the current order and can move as records change. Search also accepts
`offset`. Complete backend overrides must include the `pagination` section.

Gallery responses also include `next_cursor`; send it as `after` with the same
filters and sort to continue. Do not combine it with a nonzero offset. Revisits
return `next_cursor` alongside `revisits`. Comments, active challenges, and nearby
markers keep their array bodies and provide a `Link: <...>; rel="next"` header;
follow that URL until the header is absent. CORS exposes `Link` to browser clients.
Comments and revisits default to 50 rows, challenges to 100, and nearby markers to
`map.nearby_page_size` (1,000). Their maxima are 100, 100, 100, and
`map.nearby_max_limit` (10,000), respectively. Nearby results use newest-first
order within the requested radius, capped by `map.max_nearby_radius_m`.

Cursors retain the last sort values and ID, so deleting that row or inserting
newer rows does not shift a chronological continuation. They are validated against
the endpoint and filters; `pagination.max_cursor_bytes` defaults to 2,048. These
pages reflect current visibility. They do not freeze likes or moderation changes,
so the popular gallery order may move as likes change. Clients must treat cursors
as opaque strings and restart when changing filters.

Account upload and notification responses preserve `items`, totals, and legacy
offset parameters, and add `next_cursor`. Continue with `after`, keeping the upload
status filter unchanged. Cursors are scoped to the authenticated account. These
lists default to 20 rows and accept at most 100. The browser shows the server's
total for the current upload filter and offers controls to load further pages.

An upload timeline returns up to 100 status changes and 100 metadata edits by
default, with independently nullable `next_status_cursor` and
`next_metadata_cursor`. Continue a stream with `section=status` or
`section=metadata` and its corresponding `after`; the other stream is empty in
that response. A smaller `limit` applies to each requested stream. Ownership is
checked on every request, including continuations.
`web.geolocation_timeout_seconds` bounds device-location requests from 1 to 60
seconds. Include this field in complete configuration overrides.

Use [the API environment example](../apps/api/.env.example) for service settings.
Set distinct user/admin JWT secrets and explicit `ALLOWED_ORIGINS` in production.
`APP_BASE_URL` is the public frontend origin used in email links; that origin must
also route `/api` to the API. Email delivery requires `RESEND_API_KEY` and a
verified `EMAIL_FROM`. `APP_BASE_URL` must be an HTTPS origin, with no path, query,
fragment, or credentials; HTTP is allowed for localhost development. A trailing
slash is supported. Invalid link configuration prevents API startup.

Without a nonempty key, email delivery is disabled and startup emits a warning.
Send attempts return an explicit disabled-delivery error, which account handlers
log without tokens or email addresses. Provider errors report only a safe category
and HTTP status; response bodies are never logged because they can echo links.
Registration still creates the account when email delivery fails. Password-reset
requests keep the same neutral response for existing and unknown accounts.

`email.request_timeout_ms` bounds provider requests (100–30000 milliseconds;
default 10000). Requests reuse one client, follow no redirects, and are not retried
automatically. Include the `email` section in complete runtime policy overrides.

| Layer                      | Behavior                                                           |
| -------------------------- | ------------------------------------------------------------------ |
| Geocoding searches         | Bounded PostgreSQL cache and shared provider rate gate             |
| Gallery responses          | Bounded memory cache in each API process; no Redis commands        |
| API browser responses      | `Cache-Control: no-store`; no service-worker API cache             |
| React Query                | Configured freshness and retries; invalidate after relevant writes |
| Static assets              | Versioned build assets and service-worker precache                 |
| R2 images                  | Network requests only in the service worker                        |
| Abuse controls             | Atomic Redis counters                                              |
| Analysis jobs              | PostgreSQL rows, leases, retries, and completion                     |

Site updates wait until a user chooses **Reload**, so running pages keep their
current lazy-loaded modules. Updating one tab does not reload another tab's
unsaved form. A missing module shows **Reload page**, which loads the current
application instead of retrying the browser's rejected import. Saved uploads in
IndexedDB survive this reload; unsaved form changes should be saved first.

Successful gallery writes invalidate the local response cache. A generation
check prevents an older load from refilling it after invalidation. Cached gallery,
density, and location-count requests also read the public epoch and writer counters
from the primary PostgreSQL database. Each database backend updates its own counter
in the same transaction as changes to uploads, cities, or region policies. Cache
keys include the epoch and a hash of all committed counters. Independent writes
do not compete for one counter row.
A request beginning after a moderation commit therefore uses the new revision on
every replica. Requests already in progress may finish with their earlier version.

`cache.freshness_timeout_ms` bounds the revision read, including pool waits, from
100 to 5,000 milliseconds (default 3,000). A failed read returns HTTP 503. Include
this field in complete runtime overrides. This guarantee applies to new API
requests; public images, CDN copies, and content already delivered to clients
follow their own retention policies.

Inactive backend counters are removed every `cache.cleanup_interval_seconds`
(default 300, range 30–3,600), within `cache.maintenance_timeout_ms` (default 5,000,
range 100–5,000), in batches of at most `cache.cleanup_batch_size` rows (default
1,000, range 1–10,000). Cleanup rotates the epoch in the same transaction so removing
counters cannot revive an older cache key. Multiple replicas share one cleanup
advisory lock; active writers keep their counters.

Stored values retain their Rust types; hits clone them without JSON decoding.
Admission and eviction use
key length plus serialized value size as a capacity weight. Typed allocations,
container overhead, and active requests also contribute to process memory.
Errors and oversized values are not cached; a zero TTL bypasses caching.

Typing in the city picker searches saved cities only. Search worldwide starts
an explicit provider lookup. [Nominatim’s policy](https://operations.osmfoundation.org/policies/nominatim/)
does not permit autocomplete requests.
Postal lookups and city discovery share one Nominatim client per API process.
The `geocoding` policy sets its endpoint, timeouts, response size, cache capacity,
and request spacing. All replicas must share PostgreSQL and the same policy.
Calls from other applications are outside this gate. Coordinate their provider
budget separately.

Successful results stay cached for 30 days; empty results stay for one hour.
Expired rows are removed on writes; the oldest rows are evicted at capacity.
The defaults allow 10,000 entries of at most 256 KiB each. Database storage and
indexes need additional space. These lookups use no Redis commands.

Cache hits work during provider cooldowns. An uncached lookup claims one shared
lease; competing lookups fail promptly instead of queuing. Requests are at least
1.1 seconds apart, with no automatic retries or redirects. Provider failures
start a 60-second cooldown; `Retry-After` can extend it. A cancelled request holds
its lease until the total timeout plus request interval passes. Cache or database
failures prevent external requests.

Uploads survive failed lookups without map coordinates. Admin > Locations can
review them later; no background geocoding retry runs. Include `geocoding` in
complete runtime overrides before deploying. The migration adds only cache and
gate tables; an application rollback can leave them in place. Check provider
terms and OpenStreetMap attribution when changing the endpoint.

An upload record, its owner, and its analysis job commit in one PostgreSQL transaction
when `ENABLE_ML_PROCESSING` is true. Workers run when `ENABLE_ML_WORKER` is also
true. Disabling the worker preserves queued work. Multiple workers use locked
claims and unique lease tokens; an expired worker cannot commit results or
acknowledge a newer claim. Results and job completion commit together.

PostgreSQL notifications wake idle workers. `queue.poll_seconds` also bounds the
wait after lost notifications; delayed retries and lease expiry can wake earlier.
Each claim consumes an attempt, including claims abandoned by a killed worker.
Retries use configured backoff. Exhausted jobs remain in `analysis_jobs` with a
safe error code until the upload is deleted or an operator retries them.

The defaults allow three attempts, a 240-second processing deadline, and a
300-second lease. The deadline must leave at least five seconds within its lease.
Recovery checks run every 300 seconds in batches of at most 100 uploads. They
recover unreviewed pending uploads written by old producers during deployment;
existing completed or failed jobs retain their attempt history.

For complete `TTL_LIMITS_FILE` overrides, copy the current `queue` and
`redis_budget` sections from `runtime.json`. Redis queue timeouts and idle-pop
estimates have been removed. Analysis workers issue no Redis commands. The
50,000-command monthly allowance and 15,000-command reserve describe the abuse
control budget; measure provider usage and keep abuse controls enabled.

Redis connection setup has a 3,000 ms deadline, including TLS and authentication;
commands have a 2,000 ms response deadline. A protected request allows at most
5,000 ms for setup and its quota claim. Errors return 503, and uncertain claims
are never retried. These budgets allow remote provider latency without granting
access when protection or public-data freshness cannot be verified.

For the Redis-to-PostgreSQL cutover:

1. Set `ENABLE_ML_WORKER=false` on old deployments before deploying the new code.
2. Deploy the API. The migration schedules existing unreviewed pending uploads;
   ownership and new jobs are persisted together by new producers.
3. Enable workers on the intended instances. Check ready, running, and failed job
   counts before retiring the legacy `ml_jobs` and `ml_jobs_dlq` Redis lists;
   this deployment leaves those lists intact.

Pause processing with `ENABLE_ML_WORKER=false`; durable work stays stored.
Rollback requires a migration-compatible build that preserves the PostgreSQL
queue. Follow the [migration guide](MIGRATIONS.md).

Offline uploads are separated by backend and build mode. The legacy `tyl-offline`
database is preserved without automatic replay because its destination is unknown.
Review pending uploads before changing a production proxy's backend. Every new
queued record also carries its verified creator's account ID. Counts and replay
use that account's index only. Older records without an owner remain preserved
and quarantined; signing in never adopts them automatically. Credentials are not
stored in queued records.

Logout/account changes cancel old user requests and replay, replace the query
cache, and remount page state. Late responses cannot replace the next account or
clear its credentials. Saved blobs remain available when their creator signs in
again. Web Locks coordinate tabs, and each attempt retains its idempotency key.
Fenced per-record leases protect retries and discard actions when Web Locks are
unavailable; an abandoned lease becomes reclaimable after the upload deadline.

`/me/queue` lists saved photos for the signed-in account with retry, download,
and discard actions. Failed requests retain the original blob. Invalid submissions
need correction; 401 responses require sign-in, and 429 responses honor Retry-After.
The quota check returns its remaining wait in the existing Redis call; the API
exposes Retry-After to browser clients without adding a provider request.
Temporary failures retry on startup, reconnection, or explicit retry. There is no
background retry loop. The `web.offline_*` limits bound account storage and pages,
set the default retry delay, and reserve a margin after the upload timeout.
Frontend values are compiled from runtime.json; complete backend overrides must
also include these fields. Browser storage may be cleared by its user or browser.

## Deployment and recovery

For Supabase-hosted PostgreSQL, keep **Enable Data API** off in the Data API
integration settings. Browser and mobile clients call the Rust HTTP API, which
connects directly to PostgreSQL; the generated Supabase REST endpoints are not
part of the application. Disabling them keeps database access behind the Rust
API's authentication, moderation, and request limits. This setting does not
disable direct PostgreSQL connections, Supabase Auth, Storage, or Realtime.

The platform owns PostGIS's `spatial_ref_sys` reference table on the current
project. The project database role cannot enable RLS on it (`must be owner of
table`). Keep the Data API disabled and review remaining function and extension
advisories separately. Confirm the saved setting and check `/health`, public gallery,
and map responses after changing it. See [Supabase's Data API hardening guide](https://supabase.com/docs/guides/database/hardening-data-api#disable-the-data-api).

SIGTERM and Ctrl-C stop HTTP admission and new background claims. Existing HTTP
requests and worker operations share a 25-second deadline. Workers reserve the
last two seconds to release interrupted claims; analysis keeps its consumed
attempt and retry backoff, while an unstarted claim keeps its attempt budget.
Cleanup releases its claim for another worker. Database outages or lost claim
responses still recover through lease expiry.

All workers are supervised. An unexpected exit stops the service so its host can
restart it. At the deadline, unfinished async work is canceled and runtime
teardown waits at most one further second for native blocking operations. The
bundled budget fits Render's 30-second termination window. Full `TTL_LIMITS_FILE`
overrides must include `shutdown`; validation bounds draining to 25 seconds and
runtime teardown to three seconds. A forced kill still relies on durable leases
and tracked upload attempts.

Build from the repository root:

```bash
docker build -f apps/api/Dockerfile -t ttl-api:test apps/api
docker build -f apps/web/Dockerfile -t ttl-web:test .
node scripts/container-smoke.mjs
```

The web container uses same-origin API calls and proxies `/api` and `/ws` to
`backend:3000`. Join both containers to a network where that hostname resolves.
For a separate API origin, pass `--build-arg VITE_API_URL=https://your-api-host`
when building the web image and allow the frontend origin in API CORS settings.
Vercel builds use the root [vercel.json](../vercel.json). Render deploys from GitHub. The release check waits for the expected commit in
`/health`, compares the API and web public limits digests, then checks gallery
access from the production origin and a protected operation. Run
`node scripts/check-release.mjs "$(git rev-parse origin/main)"` to repeat it.

The administrator metrics endpoint reports cumulative pool wait and query
milliseconds for revision checks, limiter errors and timeouts, and local cache
hits and loads. Divide deltas by attempts over the same interval. Job counts
come from PostgreSQL and are null when the database cannot answer within two
seconds. A null queue age means no job is due. Backup age is measured separately
by the Redis Command Budget workflow.

The Containers workflow builds both images and runs the smoke script against
disposable PostGIS/Redis services. It verifies native library resolution and real
model inference, database migrations at startup and restart, health, SPA routes
and assets, proxied JSON endpoints, and WebSocket upgrades. The script removes
only its own containers/network. `TTL_API_IMAGE` and `TTL_WEB_IMAGE` override the
image tags. Render continues to use its existing API Docker build context.

The same check starts two analysis workers, observes an idle queue poll, and
records Redis connection setup, admitted attempts, exhausted quotas, and a second
replica's shared quota. It checks committed moderation visibility, 30 concurrent
reads, Redis failure, missing freshness state, and recovery. It also restores a
PostgreSQL dump into a separate database, rotates the cache epoch, and starts an
API against it. `TTL_OPERATIONS_REPORT` saves the result as JSON; the Containers
workflow retains it for 14 days. These are disposable container checks. Repeat
the relevant checks against designated staging services before releasing a new
infrastructure configuration.

Configure external monitoring for two consecutive failed readiness probes, any
abuse-control 503s, sustained HTTP 5xx responses, failed or aging jobs, and backup
age or restore failures. Use each replica's authenticated metrics endpoint for
request counts and latency buckets. Aggregate counts and buckets across replicas;
do not average per-replica percentiles. Keep provider usage and object-storage
retention alerts separate. A database dump contains object addresses, not image
bytes; recover those through the storage provider's retention policy.

The scheduled Keep Backend Alive workflow checks readiness every five minutes
from 09:00 through 21:55 UTC and fails after one bounded retry. Enable Actions
failure notifications for that workflow. A missed schedule cannot report its own
failure. Set `MONITOR_HEARTBEAT_URL` to a private HTTPS heartbeat address run
outside GitHub, with an hourly period and a grace period for delayed jobs.
Only successful scheduled budget, API and backup checks send a heartbeat.
Test delivery by pausing the heartbeat at the monitor and verifying receipt
with the on-call person. A manual workflow run cannot reset this timer.

Render normally deploys on commit. If the release stays stale, check the Render
build log first. In **Verify Render release**, select **main** and enable
**Request a fresh Render deploy** to send one POST to `RENDER_DEPLOY_HOOK`.
The job then verifies the commit, public limits, CORS, gallery and protected
operation. Push events never send a second deployment request.

### Recovering photos

The database backup stores object references. Recovery of image bytes requires
a separately retained copy or provider retention. Record the R2 retention
window and object inventory before relying on a recovery point. Restore the
database and matching objects into isolated destinations. Disable writers and
workers until the inventory matches originals and thumbnails, then check
visibility and a sample download before switching traffic. Keep the old
destinations intact until recovery and deletion checks pass. Treat missing
objects as a partial recovery.

The gallery and map request `/ws/feed?mode=refresh`. A hint, lag or reconnect
causes a fresh authorized read. Legacy subscribers still receive only visible
IDs. Hiding a photo removes it from discovery. An existing public object URL
can still work after withdrawal. For origin revocation, provision private
storage, authorize each read or issue short-lived signed URLs, migrate the
analysis reader, then disable the public origin and purge CDN copies. Check
that shared photos still work before deleting any object.

Before release, back up PostgreSQL, review migration compatibility, set secrets,
match the configured worker count to deployment, and verify TLS and routing.
Migrations run before the API listener and workers start. Missing history is
rejected by default; remove existing `IGNORE_MISSING_MIGRATIONS=true` overrides.
Follow the [migration and recovery guide](MIGRATIONS.md) for immutable SQL,
upgrade checks, and compatible rollback/restore steps.
Test sign-in, upload, moderation, email links, and an
existing service worker's upgrade on designated test records. Measure Redis usage
after deployment; abuse controls use Redis, while background job coordination
uses PostgreSQL.

`/health` checks the public revision within the same freshness budget and returns
503 when it is unavailable. Its `database` and `cache_consistency` fields separate
database reachability from missing freshness metadata. Protected writes check
Redis during actual operations; health probes issue no Redis commands. Monitor
service errors and Redis usage separately. Keep the previous application image available. Revert a frontend
release through its host; for backend rollback, first confirm the previous binary
supports the current schema. Use the migration's recovery plan when it does not.

Restore a complete PostgreSQL backup while application traffic and workers are
stopped. Before resuming requests, rotate the cache epoch so restored counters
cannot match entries retained by a replica:

```sql
INSERT INTO public_cache_revision(singleton) VALUES (true)
ON CONFLICT (singleton) DO UPDATE SET epoch = gen_random_uuid();
```

The free encrypted application-database export, retention policy, and isolated
recovery procedure are documented in [Database backups](BACKUPS.md). A scheduled
workflow is not production backup evidence until its first export and recovery
drill succeed.

Verify healthy probes and public visibility through each replica before restoring
traffic. Roll back to an image that still checks public revisions to preserve the
cross-replica guarantee; the metadata table and triggers can remain in place.

## Response contracts

Public content responses use explicit allowlists in
`apps/api/src/presentation/http/contracts.rs`. Domain `Lettering` and `Comment`
are not serializable: adding an internal field cannot expose it through JSON.
Authenticated owner and admin handlers have separate response structs; public
comments never use account email as the display-name fallback. Owner moderation
feedback and administrator evidence stay in their respective authenticated routes.
Lettering statuses on the wire use uppercase values such as `APPROVED`.

`packages/types` exports the actual Rust response types. From `apps/api`, run
`cargo run --locked --example generate_contracts` after changing a contract and
commit `packages/types/src/generated/contracts.ts`. CI runs the generator with
`-- --check` before type-checking the client and fails on drift. Do not add a
parallel interface or export domain/database entities from a route. The privacy
regression checks exact public/owner field sets and verifies that administrator
review retains the evidence it needs.

## Request telemetry

`GET /api/v1/admin/metrics` requires an administrator token. It returns completed
HTTP request counts, status classes, total/maximum latency in milliseconds, and
cumulative latency buckets for the current instance. `observation_seconds` starts
when its collector is created. Measurements reset on restart; replicas have
independent snapshots. Latency covers handling up to response headers; streaming
body and WebSocket connection time are outside that interval.

Labels use registered route templates, normalized methods, and status classes.
Unmatched URLs share one label. Request headers, query strings, content, OCR
results, and arbitrary source-error strings are excluded from telemetry. Each
request receives a server-generated `x-request-id` for correlating completion
and diagnostic-category events. Provider and database failure details must be
classified before logging; the email service has an explicit redacted error type.

Heuristic style labels have no calibrated confidence value. New analysis writes
store `NULL`, and public image metadata withholds legacy heuristic scores.

Recognized text comes only from the configured image-to-text provider. Without
both `HUGGINGFACE_TOKEN` and an explicit `ocr.endpoint`, text and script remain absent. The bundled ONNX model emits
boxes, class IDs, and scores; those outputs cannot recognize words. Provider
errors leave analysis unfinished for durable retry. An empty recognition result
stays empty, and neither path invents a title or script.

`ocr.endpoint` selects an HTTPS endpoint accepting image bytes and returning
`generated_text`, either as one object or a one-item array. It defaults to `null`;
configure a deployed inference endpoint with verified provider support before
enabling recognition. A public model listing does not establish hosted inference
availability. Each job attempt makes one provider request with
the existing HTTP timeout and response-size budget. Full limit overrides must
include `ocr`.

## Automatic approval

Automatic approval only changes unreviewed `PENDING` uploads to `APPROVED`.
ML retries, delayed results, and optional age-based approval preserve moderator
decisions. A failed job write rolls back its upload and ownership. Disabling ML
keeps immediate approval for new, unreviewed uploads in the creation transaction.
Replaying the receipt never changes the decision. Age approval defaults to off.
When enabled it skips uploads with analysis jobs, including exhausted attempts.
Retry failed jobs or use manual moderation. New automatic history entries record
the policy as the actor and preserve the contributor as the owner.

## Failed jobs

Admin > Failed jobs lists exhausted image analysis and file cleanup failures,
including cleanup already scheduled for automatic retry. Review the cause, then
request a retry. Analysis can only retry an unreviewed, pending upload. It gets
a fresh attempt budget; an active or completed job cannot be reset. File cleanup
keeps its attempt history and storage URL checks. Review storage settings before
retrying an unrecognized file address. Running cleanup claims remain protected.

The administrator routes are `GET /api/v1/admin/jobs/analysis` and
`GET /api/v1/admin/jobs/cleanup`, with `after` UUID cursors and page sizes from
one to 100 (default 25). Analysis `/{id}/retry` POST requests require `finished_at`
from inspection; cleanup requests require the displayed `available_at` and
`attempts`. A changed job returns 409 and needs a refresh. Each accepted retry commits
with an audit record, and analysis wakes workers only after commit. Lists exclude
lease tokens and full storage object addresses. Expired sessions return to admin
sign-in; responses from an earlier admin session cannot replace current data or
clear a replacement credential.
