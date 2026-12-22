import { invoke } from "@tauri-apps/api/core";
import { errorMessage } from "./errorMessage";

/**
 * Something the window tried didn't work. `message` starts with its code from
 * `uq/diag/emobie.toml` (`[EMOBIE-012] could not …`). The app logs it with its other problems, so
 * uQ's Settings › Problems can explain it; the console keeps the whole error.
 */
export function problem(message: string, error: unknown): void {
  console.error(message, error); // uq-diag: passed on
  invoke("log_problem", { message: `${message}: ${errorMessage(error, "unknown error")}` }).catch(() => {
    // The console has it.
  });
}
