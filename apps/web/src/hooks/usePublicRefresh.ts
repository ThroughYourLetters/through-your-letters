import { useEffect, useRef } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { API_BASE_URL } from "../constants";
import { invalidatePublicLetterings } from "../lib/publicQueries";

export function usePublicRefresh(onRefresh?: () => void) {
  const client = useQueryClient();
  const callback = useRef(onRefresh);
  callback.current = onRefresh;

  useEffect(() => {
    let ws: WebSocket | null = null;
    let reconnectTimer: number | undefined;
    let timer: number | undefined;
    let attempt = 0;
    let stopped = false;
    let refreshing = false;
    let pending = false;

    // Coalesce bursts, stagger tabs and catch up after a refresh in flight.
    const schedule = () => {
      if (stopped || document.hidden) return;
      pending = true;
      if (timer !== undefined || refreshing) return;
      timer = window.setTimeout(
        async () => {
          timer = undefined;
          pending = false;
          refreshing = true;
          try {
            callback.current?.();
            await invalidatePublicLetterings(client);
          } finally {
            refreshing = false;
            if (pending) schedule();
          }
        },
        300 + Math.random() * 700,
      );
    };

    function connect() {
      if (stopped) return;
      const wsBase = API_BASE_URL.replace(/^http/, "ws");
      const socket = new WebSocket(`${wsBase}/ws/feed?mode=refresh`);
      ws = socket;
      socket.onopen = () => {
        if (attempt > 0) schedule();
        attempt = 0;
      };
      socket.onmessage = (event) => {
        try {
          const type = JSON.parse(event.data)?.type;
          if (type === "REFRESH" || type === "PROCESSED") schedule();
        } catch {
          // Ignore malformed payloads.
        }
      };
      socket.onclose = () => {
        if (stopped) return;
        const delay = Math.min(1000 * 2 ** attempt, 30000);
        attempt++;
        reconnectTimer = window.setTimeout(connect, delay);
      };
      socket.onerror = () => socket.close();
    }

    connect();
    document.addEventListener("visibilitychange", schedule);
    return () => {
      stopped = true;
      document.removeEventListener("visibilitychange", schedule);
      window.clearTimeout(reconnectTimer);
      window.clearTimeout(timer);
      ws?.close();
    };
  }, [client]);
}
