import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "vite";
import { t3FeedbackPlugin } from "./src/components/feedback/bridge.ts";

export default defineConfig({
  publicDir: "src/components/pwa",
  plugins: [tailwindcss(), t3FeedbackPlugin()],
  server: {
    proxy: { "/api": process.env.TAVERNE_URL ?? "http://127.0.0.1:8000" },
  },
});
