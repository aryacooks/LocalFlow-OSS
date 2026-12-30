import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import TinyLanguages from "./TinyLanguages";
import { useAppStore } from "../lib/store";

const state = vi.hoisted(() => ({ languages: "en", hindi: false }));
const api = vi.hoisted(() => ({
  listLanguagePacks: vi.fn(async () => [
    { id: "pack:en-es-it-pt", langs: ["en", "es"], size_mb: 32, installed: true, base: true },
    { id: "pack:hi-mr-ur", langs: ["hi", "mr", "ur"], size_mb: 32, installed: state.hindi, base: false },
  ]),
  getSetting: vi.fn(async () => state.languages),
  setSetting: vi.fn(async (_k: string, v: string) => { state.languages = v; }),
  setLanguages: vi.fn(async () => {}),
  deleteModel: vi.fn(async () => { state.hindi = false; }),
  cancelDownload: vi.fn(),
}));
vi.mock("../lib/ipc", () => api);

beforeEach(() => {
  state.languages = "en";
  state.hindi = false;
});

it("adds a language with its pack, turning on only that one, and deletes it again", async () => {
  const start = vi.fn(async (id: string) => {
    useAppStore.setState({ modelDownloads: { [id]: 40 } });
    state.hindi = true;
    useAppStore.setState({ modelDownloads: {} });
  });
  useAppStore.setState({ startModelDownload: start, language: "auto", modelDownloads: {} });
  render(<TinyLanguages onDevanagari={() => {}} />);

  // The base pack can't be deleted.
  await screen.findByRole("button", { name: "English" });
  expect(screen.queryByRole("button", { name: /Delete the/ })).toBeNull();

  fireEvent.click(screen.getByRole("button", { name: /Add a language/ }));
  await act(async () => { fireEvent.click(await screen.findByRole("button", { name: /^Marathi/ })); });
  expect(start).toHaveBeenCalledWith("pack:hi-mr-ur");
  await waitFor(() => expect(state.languages).toBe("en,mr"));
  expect((await screen.findByRole("button", { name: "Marathi" })).getAttribute("aria-pressed")).toBe("true");
  expect(screen.getByRole("button", { name: "Hindi" }).getAttribute("aria-pressed")).toBe("false");

  // Two clicks to delete; its languages go too.
  const del = () => screen.getByRole("button", { name: /Delete the Hindi/ });
  fireEvent.click(del());
  expect(api.deleteModel).not.toHaveBeenCalled();
  await act(async () => { fireEvent.click(del()); });
  await waitFor(() => expect(state.languages).toBe("en"));
  await waitFor(() => expect(screen.queryByRole("button", { name: "Marathi" })).toBeNull());
});

it("always keeps one language on", async () => {
  useAppStore.setState({ language: "auto", modelDownloads: {} });
  render(<TinyLanguages onDevanagari={() => {}} />);
  const en = await screen.findByRole("button", { name: "English" });
  await waitFor(() => expect(en.getAttribute("aria-pressed")).toBe("true"));
  fireEvent.click(en);
  expect(state.languages).toBe("en");
});
