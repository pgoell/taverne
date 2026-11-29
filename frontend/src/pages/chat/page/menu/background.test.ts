import { Schema } from "effect";
import { describe, expect, it } from "vitest";
import { ChatPage } from "../../messages/Message.ts";
import { backgroundUrl, exportUrl, lockedBackground, thumbnailUrl } from "./background.ts";

const header = (background: unknown) => ({
  user_name: "You",
  chat_metadata: { custom_background: background },
});

describe("lockedBackground", () => {
  it("reads the file name out of the CSS url() the server writes", () => {
    expect(lockedBackground(header('url("backgrounds/sunset%20bay.jpg")'))).toBe("sunset bay.jpg");
  });

  it("reads a url() written without quotes or with single ones", () => {
    expect(lockedBackground(header("url(backgrounds/moon.png)"))).toBe("moon.png");
    expect(lockedBackground(header("url('backgrounds/moon.png')"))).toBe("moon.png");
  });

  it("reads a bare path, as older chats hold it", () => {
    expect(lockedBackground(header("backgrounds/moon.png"))).toBe("moon.png");
  });

  it("keeps a name whose escapes do not decode", () => {
    expect(lockedBackground(header('url("backgrounds/100%.jpg")'))).toBe("100%.jpg");
  });

  it("has no background for a chat that locks none", () => {
    expect(lockedBackground(header(null))).toBeUndefined();
    expect(lockedBackground(header(""))).toBeUndefined();
    expect(lockedBackground(header('url("")'))).toBeUndefined();
    expect(lockedBackground({ user_name: "You" })).toBeUndefined();
    expect(lockedBackground(undefined)).toBeUndefined();
  });
});

describe("a chat page as the server sends it", () => {
  const decode = Schema.decodeUnknownSync(ChatPage);
  const note = { prompt: "", interval: 1, position: 1, depth: 4, role: 0 };
  const page = { revision: "r", total: 1, start: 0, messages: [], note };

  it("carries the header a locked background is read from", () => {
    const read = decode({ ...page, header: header('url("backgrounds/moon.png")') });
    expect(lockedBackground(read.header)).toBe("moon.png");
  });

  it("reads a chat whose file has no header at all", () => {
    expect(lockedBackground(decode({ ...page, header: null }).header)).toBeUndefined();
    expect(lockedBackground(decode(page).header)).toBeUndefined();
  });
});

describe("background URLs", () => {
  it("escapes a name the server would read as another path", () => {
    expect(backgroundUrl("sunset bay.jpg")).toBe("/api/backgrounds/sunset%20bay.jpg");
    expect(thumbnailUrl("a/b.jpg")).toBe("/api/backgrounds/a%2Fb.jpg/thumbnail");
  });

  it("round-trips a locked name back to the URL that shows it", () => {
    const name = "night (2).jpg";
    const locked = lockedBackground(header(`url("backgrounds/${encodeURIComponent(name)}")`));
    expect(locked).toBe(name);
    expect(backgroundUrl(name)).toBe("/api/backgrounds/night%20(2).jpg");
  });
});

describe("exportUrl", () => {
  it("names the chat and the form the file takes", () => {
    expect(exportUrl("Ada", "Ada - 2024-01-01@10h00m00s", "jsonl")).toBe(
      "/api/characters/Ada/chats/Ada%20-%202024-01-01%4010h00m00s/export?format=jsonl",
    );
    expect(exportUrl("Ada", "chat", "txt")).toBe(
      "/api/characters/Ada/chats/chat/export?format=txt",
    );
  });
});
