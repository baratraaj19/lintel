// Entry point of preview.html. `./host` must be evaluated first: it installs the
// IPC shim that src/notch.ts talks to.
import "./host";
import "../src/notch.ts";
import { host } from "./host";

function button(label: string, onClick: () => void): HTMLButtonElement {
  const node = document.createElement("button");
  node.type = "button";
  node.textContent = label;
  node.addEventListener("click", onClick);
  return node;
}

const bar = document.createElement("div");
bar.className = "preview-bar";

const head = document.createElement("div");
head.className = "preview-head";
head.append(
  Object.assign(document.createElement("span"), {
    className: "preview-title",
    textContent: "Notch preview",
  }),
  Object.assign(document.createElement("span"), {
    className: "preview-note",
    textContent: "mock data · real renderer and CSS",
  }),
);

const actions = document.createElement("div");
actions.className = "preview-actions";
actions.append(
  button("Idle", () => host.setSize("idle")),
  button("Live", () => host.setSize("live")),
  button("Expanded", () => host.setSize("expanded")),
  button("Pulse", () => host.pulse()),
  button("Play / pause", () => host.togglePlayback()),
  button("Pause all", () => host.togglePaused()),
);

bar.append(head, actions);
document.body.append(bar);
