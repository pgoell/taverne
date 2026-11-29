import { BrowserHost } from "@effect/ui/html";
import { Effect, Layer } from "effect";
import { FetchHttpClient } from "effect/http";
import { Bench } from "./bench/Bench.ts";

const root = document.getElementById("app");
if (root === null) throw new Error("index.html has no #app element");

Layer.launch(BrowserHost.mount(Bench, {}, root).pipe(Layer.provide(FetchHttpClient.layer))).pipe(
  Effect.runFork,
);
