import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type {
  PermissionInfo,
  SettingField,
  SettingsPage,
  SettingsPayload,
  SettingsSection,
} from "./types";
import { ACTIVITY_LABELS } from "./types";

const nav = must<HTMLElement>("nav");
const sections = must<HTMLElement>("sections");
const pageTitle = must<HTMLElement>("page-title");
const pageSub = must<HTMLElement>("page-sub");
const warnings = must<HTMLElement>("warnings");
const version = must<HTMLElement>("version");
const platform = must<HTMLElement>("platform");
const toast = must<HTMLElement>("toast");

let payload: SettingsPayload | null = null;
let activePage = "general";
let toastTimer: number | undefined;

function must<T extends HTMLElement>(id: string): T {
  const element = document.getElementById(id);
  if (!element) throw new Error(`missing element #${id}`);
  return element as T;
}

function element<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className?: string,
  text?: string,
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function notify(message: string): void {
  toast.textContent = message;
  toast.hidden = false;
  window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => {
    toast.hidden = true;
  }, 5000);
}

async function update(key: string, value: unknown): Promise<void> {
  try {
    const next = await invoke<SettingsPayload>("lintel_update_setting", { key, value });
    apply(next);
  } catch (error) {
    notify(String(error));
  }
}

// ---------------------------------------------------------------------------
// Controls
// ---------------------------------------------------------------------------

function switchControl(field: SettingField): HTMLElement {
  const button = element("button", "switch");
  button.type = "button";
  button.setAttribute("role", "switch");
  button.setAttribute("aria-checked", String(Boolean(field.value)));
  button.setAttribute("aria-label", field.label);
  button.addEventListener("click", () => {
    const next = button.getAttribute("aria-checked") !== "true";
    button.setAttribute("aria-checked", String(next));
    void update(field.key, next);
  });
  return button;
}

function selectControl(field: SettingField): HTMLElement {
  const select = element("select");
  for (const option of field.options) {
    const node = element("option", undefined, option.label);
    node.value = option.value;
    select.append(node);
  }
  select.value = String(field.value);
  select.addEventListener("change", () => void update(field.key, select.value));
  return select;
}

function textControl(field: SettingField): HTMLElement {
  const input = element("input");
  input.type = "text";
  input.value = String(field.value ?? "");
  input.spellcheck = false;
  const commit = () => {
    if (input.value !== String(field.value ?? "")) void update(field.key, input.value);
  };
  input.addEventListener("blur", commit);
  input.addEventListener("keydown", (event) => {
    if (event.key === "Enter") input.blur();
  });
  return input;
}

function numberControl(field: SettingField): HTMLElement {
  const wrap = element("div", "range");
  const input = element("input");
  input.type = "range";
  input.min = String(field.min ?? 0);
  input.max = String(field.max ?? 100);
  input.step = String(field.step ?? 1);
  input.value = String(field.value ?? field.min ?? 0);
  const output = element("output", undefined, `${input.value}`);
  input.addEventListener("input", () => {
    output.textContent = input.value;
  });
  input.addEventListener("change", () => void update(field.key, Number(input.value)));
  wrap.append(input, output);
  return wrap;
}

function priorityControl(field: SettingField): HTMLElement {
  const list = element("div", "priority");
  const order = Array.isArray(field.value) ? (field.value as string[]) : [];

  const commit = (next: string[]) => void update(field.key, next);
  const move = (index: number, delta: number) => {
    const next = [...order];
    const target = index + delta;
    if (target < 0 || target >= next.length) return;
    [next[index], next[target]] = [next[target], next[index]];
    commit(next);
  };

  order.forEach((kind, index) => {
    const row = element("div", "priority-row");
    row.append(element("span", "priority-rank", String(index + 1)));
    row.append(element("span", "priority-label", ACTIVITY_LABELS[kind] ?? kind));

    const up = element("button", "ghost", "↑");
    up.type = "button";
    up.title = "Higher priority";
    up.disabled = index === 0;
    up.addEventListener("click", () => move(index, -1));

    const down = element("button", "ghost", "↓");
    down.type = "button";
    down.title = "Lower priority";
    down.disabled = index === order.length - 1;
    down.addEventListener("click", () => move(index, 1));

    row.append(up, down);
    list.append(row);
  });
  return list;
}

function permissionsControl(field: SettingField): HTMLElement {
  const wrap = element("div");
  const permissions = Array.isArray(field.value) ? (field.value as PermissionInfo[]) : [];
  for (const permission of permissions) {
    const block = element("div", "permission");
    const head = element("div", "permission-head");
    head.append(element("h3", undefined, permission.title));
    const state = element(
      "span",
      "tag",
      permission.status === "asksWhenUsed" ? "asked when used" : "inactive",
    );
    state.dataset.state = permission.status;
    head.append(state);
    for (const os of permission.platforms) head.append(element("span", "tag", os));
    block.append(head);
    block.append(element("p", undefined, permission.why));
    block.append(
      element(
        "p",
        undefined,
        `Used by ${permission.module}. ${permission.requestedWhen}`,
      ),
    );
    wrap.append(block);
  }
  return wrap;
}

function fieldRow(field: SettingField): HTMLElement {
  const row = element("div", "field");
  row.dataset.kind = field.kind;

  if (field.kind === "note") {
    const note = element("p", "note-text");
    note.textContent = String(field.value ?? "");
    const wrap = element("div", "field-control");
    wrap.append(note);
    row.append(wrap);
    return row;
  }

  if (field.kind === "action") {
    const wrap = element("div", "field-control");
    const button = element("button", "button", field.label);
    button.type = "button";
    if (field.key === "action.reset") {
      button.dataset.tone = "danger";
      button.addEventListener("click", () => {
        if (!window.confirm("Reset every Lintel setting to its default?")) return;
        void invoke<SettingsPayload>("lintel_reset_settings")
          .then(apply)
          .catch((error: unknown) => notify(String(error)));
      });
    }
    wrap.append(button);
    row.append(wrap);
    if (field.help) {
      const copy = element("div", "field-copy");
      copy.append(element("p", "field-help", field.help));
      row.prepend(copy);
    }
    return row;
  }

  const copy = element("div", "field-copy");
  copy.append(element("label", undefined, field.label));
  if (field.help) copy.append(element("p", "field-help", field.help));
  row.append(copy);

  const control = element("div", "field-control");
  switch (field.kind) {
    case "bool":
      control.append(switchControl(field));
      break;
    case "select":
      control.append(selectControl(field));
      break;
    case "text":
      control.append(textControl(field));
      break;
    case "number":
      control.append(numberControl(field));
      break;
    case "priority":
      control.append(priorityControl(field));
      break;
    case "permissions":
      control.append(permissionsControl(field));
      break;
    default:
      control.append(element("span", "note-text", String(field.value ?? "")));
  }
  row.append(control);
  return row;
}

function renderSection(section: SettingsSection): HTMLElement {
  const wrapper = element("section", "section");
  wrapper.append(element("h2", undefined, section.title));
  const rows = element("div", "rows");
  for (const field of section.fields) rows.append(fieldRow(field));
  wrapper.append(rows);
  return wrapper;
}

function renderNav(pages: SettingsPage[]): void {
  nav.replaceChildren();
  pages.forEach((page) => {
    if (page.id === "media" || page.id === "permissions") {
      const divider = element(
        "div",
        "nav-divider",
        page.id === "media" ? "Modules" : "Security",
      );
      nav.append(divider);
    }
    const button = element("button", "nav-item");
    button.type = "button";
    button.setAttribute("aria-current", page.id === activePage ? "page" : "false");

    const dot = element("span", "dot");
    const key = page.id === "general" ? "" : page.id;
    if (key) {
      const module = payload?.snapshot.modules.find((item) => item.key === key);
      if (module) {
        dot.dataset.on = String(module.enabled);
        dot.dataset.soon = String(!module.implemented);
      } else {
        dot.hidden = true;
      }
    } else {
      dot.hidden = true;
    }
    button.append(dot);
    button.append(element("span", undefined, page.title));
    button.addEventListener("click", () => {
      activePage = page.id;
      render();
    });
    nav.append(button);
  });
}

function render(): void {
  if (!payload) return;
  const { schema } = payload;
  const page = schema.pages.find((item) => item.id === activePage) ?? schema.pages[0];
  activePage = page.id;

  pageTitle.textContent = page.title;
  pageSub.textContent = page.subtitle;
  version.textContent = `v${schema.version}`;
  platform.textContent = schema.platform.osLabel;

  renderNav(schema.pages);

  warnings.replaceChildren();
  for (const message of schema.warnings) {
    warnings.append(element("div", "warning", message));
  }

  sections.replaceChildren();
  for (const section of page.sections) sections.append(renderSection(section));
}

function apply(next: SettingsPayload): void {
  payload = next;
  render();
}

document.getElementById("hide")?.addEventListener("click", () => {
  void getCurrentWindow().hide();
});

void invoke<SettingsPayload>("lintel_settings")
  .then(apply)
  .catch((error: unknown) => {
    sections.textContent = `Lintel settings could not be loaded: ${String(error)}`;
  });
