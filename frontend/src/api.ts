// Dünne Schicht über die Tauri-Befehle. Außerhalb der Desktop-App gibt es bewusst KEINE Fake-Daten:
// jeder Aufruf schlägt dann mit einer klaren Meldung fehl.
import { invoke } from "@tauri-apps/api/core";

export const inTauri = () => typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export async function call<T = unknown>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  if (!inTauri()) throw new Error("Diese Funktion gibt es nur in der installierten Desktop-App.");
  const text = await invoke<string>(cmd, args);
  return JSON.parse(text) as T;
}

export const msg = (e: unknown) => (e instanceof Error ? e.message : String(e));

export type Profile = { id: string; name: string; mcVersion: string; loader: string };
export type Pack = { slug: string; name: string; mcVersion: string; packFormat: number; formatVerified: boolean; source: string; license: string };
export type Slot = { id: string; category: string; label: string; present: boolean; verified: boolean };

export function toHex(buf: ArrayBuffer): string {
  return Array.from(new Uint8Array(buf), (b) => b.toString(16).padStart(2, "0")).join("");
}
