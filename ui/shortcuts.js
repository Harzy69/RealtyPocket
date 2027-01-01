/* Safe, application-local keyboard shortcuts for the desktop catalog.
 *
 * setupShortcuts({
 *   document?, hasOpenModal?, isBusy?, isEditing?, canEdit?,
 *   isEditorTarget?, isCatalogTarget?,
 *   onNew?, onSearch?, onSave?, onEdit?, onFilters?, onSelectAll?, onError?
 * })
 *
 * State callbacks return booleans. Target callbacks receive the focused DOM
 * node. Action callbacks may return promises. The returned function disposes the
 * listener. Install once after app initialization (reinstall replaces the old
 * listener); default modal guard recognizes any open HTML dialog.
 */
(function (global) {
  "use strict";

  const help = Object.freeze([
    Object.freeze({ keys: "Ctrl+N", label: "Новый объект (вне редактирования)" }),
    Object.freeze({ keys: "Ctrl+F", label: "Поиск по каталогу" }),
    Object.freeze({ keys: "Ctrl+S", label: "Сохранить открытый редактор объекта" }),
    Object.freeze({ keys: "Ctrl+E", label: "Редактировать выбранный объект" }),
    Object.freeze({ keys: "Ctrl+Shift+F", label: "Открыть / скрыть фильтры" }),
    Object.freeze({ keys: "Ctrl+A", label: "Выбрать все объекты при фокусе в каталоге" }),
  ]);
  const installed = new WeakMap();

  function shortcutHelp() {
    return help.map((binding) => ({ ...binding }));
  }

  function editableTarget(target) {
    return !!(
      target?.isContentEditable ||
      target?.closest?.("input, textarea, select, [contenteditable], [role='textbox'], [role='combobox'], [role='spinbutton']")
    );
  }

  function physicalKey(event) {
    const key = typeof event.key === "string" ? event.key.toLowerCase() : "";
    if (/^[a-z]$/.test(key)) return key;

    // Windows shortcuts remain available with a Cyrillic keyboard layout.
    // For ordinary Latin-speaking layouts the character key remains decisive;
    // never turn an IME/dead key or a non-letter key into a shortcut.
    if ([...key].length === 1 && /\p{L}/u.test(key)) {
      const match = /^Key([A-Z])$/.exec(event.code || "");
      if (match) return match[1].toLowerCase();
    }
    return "";
  }

  function setupShortcuts(options = {}) {
    const doc = options.document ?? global.document;
    if (!doc?.addEventListener || !doc?.removeEventListener) {
      throw new Error("Keyboard shortcuts require a document.");
    }
    installed.get(doc)?.();

    const inModal = options.hasOpenModal ?? (() => !!doc.querySelector?.("dialog[open]"));
    const busy = options.isBusy ?? (() => false);
    const editing = options.isEditing ?? (() => false);
    const canEdit = options.canEdit ?? (() => false);
    const inEditor = options.isEditorTarget ?? (() => false);
    const inCatalog = options.isCatalogTarget ?? (() => false);
    const fail = options.onError ?? (() => {});

    function handle(event) {
      if (
        event.defaultPrevented ||
        !event.ctrlKey ||
        event.altKey ||
        event.metaKey ||
        event.getModifierState?.("AltGraph") ||
        event.isComposing ||
        event.repeat ||
        inModal() ||
        busy()
      ) {
        return;
      }

      const key = physicalKey(event);
      const target = event.target ?? doc.activeElement;
      const isTyping = editableTarget(target);
      let action;

      if (editing()) {
        // Save is the one deliberate editor shortcut. Do not steal Ctrl+S
        // from an unrelated focused search/filter input.
        if (key === "s" && !event.shiftKey && (!isTyping || inEditor(target))) {
          action = options.onSave;
        } else {
          return;
        }
      } else {
        // Native editing shortcuts (Ctrl+A, select, paste etc.) keep their
        // normal semantics inside controls and content-editable elements.
        if (isTyping) return;
        if (event.shiftKey) {
          if (key === "f") action = options.onFilters;
          else return;
        } else {
          switch (key) {
            case "n":
              action = options.onNew;
              break;
            case "f":
              action = options.onSearch;
              break;
            case "e":
              if (canEdit()) action = options.onEdit;
              break;
            case "a":
              if (inCatalog(target)) action = options.onSelectAll;
              break;
            default:
              return;
          }
        }
      }

      if (typeof action !== "function") return;
      event.preventDefault();
      try {
        Promise.resolve(action()).catch(fail);
      } catch (error) {
        fail(error);
      }
    }

    doc.addEventListener("keydown", handle);
    const dispose = () => {
      doc.removeEventListener("keydown", handle);
      if (installed.get(doc) === dispose) installed.delete(doc);
    };
    installed.set(doc, dispose);
    return dispose;
  }

  global.setupShortcuts = setupShortcuts;
  global.shortcutHelp = shortcutHelp;
  if (typeof module !== "undefined" && module.exports) {
    module.exports = { setupShortcuts, shortcutHelp };
  }
})(globalThis);
