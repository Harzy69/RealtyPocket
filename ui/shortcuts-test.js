/* Run with Node.js: node ui/shortcuts-test.js */
"use strict";

const assert = require("node:assert/strict");
const { setupShortcuts, shortcutHelp } = require("./shortcuts.js");

async function test() {
  const handlers = new Set();
  const state = { busy: false, editing: false, canEdit: true, modal: false };
  const doc = {
    addEventListener(type, cb) {
      assert.equal(type, "keydown");
      handlers.add(cb);
    },
    removeEventListener(type, cb) {
      assert.equal(type, "keydown");
      handlers.delete(cb);
    },
    querySelector(selector) {
      assert.equal(selector, "dialog[open]");
      return state.modal ? {} : null;
    },
  };
  const body = {};
  const catalog = { where: "catalog" };
  const input = { closest: () => ({}), where: "search" };
  const editor = { closest: () => ({}), where: "editor" };
  const editableCatalog = { isContentEditable: true, where: "catalog" };

  const calls = [];
  const errors = [];
  const options = {
    document: doc,
    isBusy: () => state.busy,
    isEditing: () => state.editing,
    canEdit: () => state.canEdit,
    isEditorTarget: (target) => target.where === "editor",
    isCatalogTarget: (target) => target.where === "catalog",
    onNew: () => calls.push("new"),
    onSearch: () => calls.push("search"),
    onSave: () => calls.push("save"),
    onEdit: () => calls.push("edit"),
    onFilters: () => calls.push("filters"),
    onSelectAll: () => calls.push("all"),
    onError: (error) => errors.push(error.message),
  };
  let dispose = setupShortcuts(options);

  function press(key, extras = {}) {
    const before = calls.length;
    let prevented = false;
    const event = {
      key,
      code: "",
      target: body,
      ctrlKey: true,
      shiftKey: false,
      altKey: false,
      metaKey: false,
      isComposing: false,
      repeat: false,
      defaultPrevented: false,
      preventDefault() {
        prevented = true;
      },
      ...extras,
    };
    for (const cb of handlers) cb(event);
    return { prevented, actions: calls.slice(before) };
  }

  function expect(key, action, extras) {
    assert.deepEqual(press(key, extras), {
      prevented: !!action,
      actions: action ? [action] : [],
    });
  }

  expect("n", "new");
  expect("f", "search");
  expect("F", "filters", { shiftKey: true });
  expect("e", "edit");
  expect("a", null);
  expect("a", "all", { target: catalog });
  expect("a", null, { target: editableCatalog });
  expect("s", null); // no editor
  expect("s", null, { target: input });
  expect("a", null, { target: input });
  expect("f", null, { target: input });
  expect("n", null, { target: input });
  state.canEdit = false;
  expect("e", null);
  state.canEdit = true;

  // Active editor: Ctrl+S saves even when its own input has focus, but no
  // other shortcuts interfere with editing or unrelated focused controls.
  state.editing = true;
  expect("s", "save", { target: editor });
  expect("s", "save", { target: body });
  expect("s", null, { target: input });
  expect("n", null);
  expect("f", null);
  expect("e", null);
  expect("F", null, { shiftKey: true });
  expect("a", null, { target: catalog });
  state.editing = false;

  // Default modal guard and busy guard block all application shortcuts.
  state.modal = true;
  for (const key of ["n", "f", "e", "s", "a"]) expect(key, null, { target: catalog });
  state.modal = false;
  state.busy = true;
  expect("n", null);
  state.editing = true;
  expect("s", null, { target: editor });
  state.editing = false;
  state.busy = false;

  // No destructive key action, no takeover of native/browser key behavior,
  // and no duplicate dispatch on repeat or IME composition.
  expect("Escape", null);
  expect("Delete", null);
  expect("Backspace", null);
  expect("n", null, { ctrlKey: false });
  expect("n", null, { metaKey: true });
  expect("n", null, { altKey: true });
  expect("n", null, { getModifierState: (name) => name === "AltGraph" });
  expect("n", null, { repeat: true });
  expect("n", null, { isComposing: true });
  expect("n", null, { defaultPrevented: true });
  expect("N", null, { shiftKey: true });
  expect("Process", null, { code: "KeyN" });
  expect("т", "new", { code: "KeyN" });
  expect("а", "search", { code: "KeyF" });

  // Errors are surfaced to the caller; reinstalling never doubles actions.
  dispose = setupShortcuts({ ...options, onNew: () => { throw Error("sync failure"); } });
  assert.equal(handlers.size, 1);
  assert.equal(press("n").prevented, true);
  assert.deepEqual(errors, ["sync failure"]);
  dispose = setupShortcuts({ ...options, onSearch: async () => { throw Error("async failure"); } });
  assert.equal(press("f").prevented, true);
  await Promise.resolve();
  await Promise.resolve();
  assert.deepEqual(errors, ["sync failure", "async failure"]);
  dispose();
  expect("n", null);
  assert.equal(handlers.size, 0);

  const first = shortcutHelp();
  assert.equal(first.length, 6);
  assert(first.some((item) => item.keys === "Ctrl+Shift+F"));
  first[0].keys = "changed";
  assert.equal(shortcutHelp()[0].keys, "Ctrl+N");
  console.log("Shortcuts tests passed (dispatch, editor/typing/modal/busy guards, Cyrillic layout, dispose, help).");
}

test().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
