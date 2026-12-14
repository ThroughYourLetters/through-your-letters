import { setTimeout as delay } from "node:timers/promises";
import { checkApiAvailability } from "./check-api-availability.mjs";

const api = "https://through-your-letters-api.onrender.com";
const web = "https://www.throughyourletters.online";
const expected = process.argv[2];
if (!/^[a-f0-9]{40}$/.test(expected))
  throw new Error("Expected a full Git commit ID");

async function read(url) {
  const response = await fetch(url, {
    headers: { Origin: web, "Cache-Control": "no-cache" },
    redirect: "error",
    signal: AbortSignal.timeout(15000),
  });
  if (!response.ok) throw new Error(`${url} returned ${response.status}`);
  return response;
}

// Render may still be building. Exercise the protected operation only once.
const deadline = Date.now() + 25 * 60_000;
while (true) {
  try {
    const release = await (await read(`${api}/health`)).json();
    if (release.commit !== expected)
      throw new Error(`Running commit is ${release.commit ?? "unknown"}`);
    const digest = (
      await (await read(`${web}/public-limits.sha256`)).text()
    ).trim();
    if (
      !/^[a-f0-9]{64}$/.test(digest) ||
      digest !== release.public_limits_sha256
    )
      throw new Error("Web and API public limits differ");
    const gallery = await read(`${api}/api/v1/letterings?limit=1`);
    if (
      ![web, "*"].includes(gallery.headers.get("access-control-allow-origin"))
    )
      throw new Error("Gallery CORS excludes the production website");
    if (!Array.isArray((await gallery.json()).letterings))
      throw new Error("Invalid gallery response");
    break;
  } catch (error) {
    if (Date.now() >= deadline) throw error;
    console.log(error.message);
    await delay(30000);
  }
}
console.log({
  commit: expected,
  ...(await checkApiAvailability({ baseUrl: api })),
});
