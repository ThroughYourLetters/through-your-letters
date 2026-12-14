import type { ChosenLocation, UploadResponse } from "@ttl/types";
import { ApiError, fetchJson } from "../../lib/http";
import { webLimits, uploadTimeoutMs } from "../../lib/runtimeConfig";
import {
  isCurrentUserSession,
  sessionChanged,
  type UserSession,
} from "../../lib/userSession";

export interface UploadData {
  requestKey: string;
  imageBlob: Blob;
  fileName: string;
  contributorTag: string;
  pinCode: string;
  description: string;
  cityId: string;
  location?: ChosenLocation | null;
}

export async function sendUpload(
  baseUrl: string,
  data: UploadData,
  session: UserSession,
) {
  if (!isCurrentUserSession(session)) throw sessionChanged();
  const form = new FormData();
  form.append("image", data.imageBlob, data.fileName);
  form.append("contributor_tag", data.contributorTag);
  form.append("pin_code", data.pinCode);
  form.append("description", data.description);
  form.append("city_id", data.cityId);
  if (data.location) form.append("location", JSON.stringify(data.location));
  // Queue callers must record a blocked claim before expiring the session.
  const receipt = await fetchJson<UploadResponse>(
    `${baseUrl}/api/v1/letterings/upload`,
    {
      method: "POST",
      body: form,
      signal: session.signal,
      headers: {
        ...(session.token ? { Authorization: `Bearer ${session.token}` } : {}),
        "Idempotency-Key": data.requestKey,
      },
    },
    undefined,
    undefined,
    uploadTimeoutMs,
  );
  if (!isCurrentUserSession(session)) throw sessionChanged();
  if (typeof receipt?.id !== "string" || !receipt.id)
    throw new Error("Missing upload receipt");
  return receipt;
}

export function retryTime(error: ApiError): number {
  const header = error.retryAfter?.trim();
  const delay = header && /^\d+$/.test(header) ? Number(header) * 1000 : NaN;
  const parsed = header && !Number.isFinite(delay) ? Date.parse(header) : NaN;
  if (
    Number.isFinite(delay) &&
    delay >= 0 &&
    delay <= Number.MAX_SAFE_INTEGER - Date.now()
  )
    return Date.now() + delay;
  if (Number.isFinite(parsed)) return Math.max(Date.now(), parsed);
  return Date.now() + webLimits.offline_retry_delay_seconds * 1000;
}
