import { AppError } from "./client";
import { dailyApi } from "./daily";
import { extrasApi } from "./extras";
import { shopApi } from "./shop";

export * from "./types";
export { AppError };

/** Todas las órdenes al núcleo (Rust), agrupadas por tema en archivos de menos de 400 líneas. */
export const api = { ...dailyApi, ...shopApi, ...extrasApi };
