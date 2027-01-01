import type { AppError } from "@/types/bindings";

/** Backend errors arrive as AppError; anything else is an unexpected failure. */
export function toAppError(error: unknown): AppError {
  if (typeof error === "object" && error !== null && "code" in error && "message" in error) {
    return error as AppError;
  }
  const message = error instanceof Error ? error.message : String(error);
  return { code: "internal", message, remediation: null };
}
