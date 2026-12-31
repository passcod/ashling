import { For, Show, createMemo, createSignal, flush, onSettled } from "solid-js";
import type {
  Editor as Core,
  Kind,
  LayerId,
  LayerView,
  Mark,
  Op,
  View,
} from "./pkg/ashling_wasm.js";
import { createEditor, type Change, type Editor } from "./editor.js";
import { FormatBar } from "./FormatBar.js";
import { STYLE, TEXT, lookOf, type Chosen } from "./format.js";
import { shownAs } from "./Documents.js";
import { hidingIn, keepHiding } from "./hiding.js";
import { createDictation } from "./dictation.js";
import { DOCUMENT_EXTENSION, DOCUMENT_TYPE, FORMS, download, fileName } from "./files.js";
import { colour } from "./colour.js";
import { NamedStyles } from "./NamedStyles.js";
import { NARROW } from "./narrow.js";
import type { Library, Synced } from "./library.js";
import { RecordingBar, RecordingsSection } from "./RecordingsPanel.js";
import type { Session } from "./session.js";
import { StyleSettings } from "./StyleSettings.js";
import { defaults, look as styleClasses, watchDefaults } from "./style.js";
import type { Sync } from "./sync.js";
import { UpdateBanner } from "./UpdateBanner.js";

const REFUSALS: Record<string, string> = {
  notEditable: "The document can't be edited while a layer is unapplied.",
  outOfRange: "That range is outside the text.",
  empty: "That changes nothing.",
  notActive: "Only the active layer and floating classification layers can be added to.",
  noSuchLayer: "That layer isn't in this branch.",
  wrongKind: "That layer is of the wrong kind for this.",
  needsTransformationLayer: "Start a transformation layer first.",
  nothingUnapplied: "No layer is unapplied.",
  nothingToUndo: "Nothing to undo in the active layer.",
  nothingToRedo: "Nothing to redo in the active layer.",
  nameTaken: "Another style has that name.",
  noSuchStyle: "That style was removed.",
  elsewhere: "This document is being written somewhere else.",
  changed: "You've changed that part of the text since, so it stays as it is.",
  noSuchArea: "It isn't in the text any more.",
  partlyComputable: "Export isn't available while part of the text can't be computed.",
};

/** The most characters of an area's text to show outside the document. */
const EXCERPT = 60;

// spec: LST#markings
function quote(text: string): string {
  if (text === "") return "nothing";
  const chars = Array.from(text.slice(0, 2 * EXCERPT + 2));
  return chars.length > EXCERPT ? `“${chars.slice(0, EXCERPT).join("")}…”` : `“${text}”`;
}

function stateLabel(layer: LayerView): string {
  return layer.kind === "classification"
    ? layer.floating
      ? "floating classification"
      : "fixed classification"
    : `state ${layer.applied ? (layer.shown ? 2 : 3) : layer.shown ? 1 : 0}`;
}

/** How far a horizontal swipe must travel to move the panel, in CSS pixels. */
const SWIPE = 60;

type NewKind = "transformation" | "fixed" | "floating";

export function App(props: { session: Session; library: Library; sync: Sync }) {
  const [view, setView] = createSignal<View>(() => props.session.view());
  const [message, setMessage] = createSignal<string>();
  const [selection, setSelection] = createSignal({ from: 0, to: 0 });
  const [newKind, setNewKind] = createSignal<NewKind>("transformation");
  const [newName, setNewName] = createSignal("");
  const [narrow, setNarrow] = createSignal(false);
  const [panelOpen, setPanelOpen] = createSignal(false);
  const [title, setTitle] = createSignal(() => props.session.title());
  const [saving, setSaving] = createSignal(true);
  const [known, setKnown] = createSignal<Synced>();
  const [choosing, setChoosing] = createSignal(false);
  const [locked, setLocked] = createSignal(() => props.session.locked);
  const [taking, setTaking] = createSignal(false);
  const [chosen, setChosen] = createSignal<Chosen>({});
  const [form, setForm] = createSignal(FORMS[0]!.extension);
  const [byDefault, setByDefault] = createSignal(defaults());
  let editor: Editor | undefined;
  let host: HTMLDivElement | undefined;
  let workspace: HTMLElement | undefined;

  const layerById = createMemo(() => new Map(view().layers.map((l) => [l.id, l])));
  const preview = createMemo(() => !view().editable);
  const [hiding, setHiding] = createSignal<LayerId[]>(hidingIn(props.session.id()));

  // spec: LST#hiding-classified-text
  const hide = (layer: LayerId, hidden: boolean) => {
    const others = hiding().filter((l) => l !== layer);
    setHiding(hidden ? [...others, layer] : others);
    refresh();
    keepHiding(props.library, props.session.id(), hiding()).catch((error: unknown) => {
      setMessage(error instanceof Error ? error.message : String(error));
    });
  };

  const refresh = () => {
    const next = props.session.view();
    setView(next);
    // The editor reads layer details through the memos as it redraws, so they must be current.
    flush();
    editor?.sync(next, !props.session.locked, props.session.covered(hiding()));
  };

  const act = (action: (core: Core) => Op[]) => {
    const refusal = props.session.run(action);
    setMessage(refusal ? (REFUSALS[refusal] ?? refusal) : undefined);
    refresh();
    if (!narrow()) editor?.focus();
  };

  // spec: DIC#putting-a-transcript-in-the-document
  const dictation = createDictation({
    document: props.session.id(),
    library: props.library,
    sync: props.sync.recordings,
    editor: () => editor,
    want: (wanted) => (props.session.wanted = wanted),
    signedIn: () => props.sync.signedIn() !== undefined,
    insert(at, transcript, tidied, more) {
      const now = Date.now();
      const refusal = props.session.run((core) => core.dictate(at, transcript, tidied, more, now));
      if (refusal) return REFUSALS[refusal] ?? refusal;
      editor?.inserting(at);
      refresh();
      return undefined;
    },
    layer: () => props.session.transcriptLayer(),
    reworkable: (transcript) => {
      const found = props.session.reworkable(transcript);
      return "refusal" in found ? { refusal: REFUSALS[found.refusal] ?? found.refusal } : found;
    },
    rework(transcript, was, reworked) {
      const now = Date.now();
      const refusal = props.session.run((core) => core.rework(transcript, was, reworked, now));
      if (refusal) return REFUSALS[refusal] ?? refusal;
      refresh();
      return undefined;
    },
    mark(transcript, marks) {
      const now = Date.now();
      const refusal = props.session.run((core) => core.markAsides(transcript, marks, now));
      if (refusal) return REFUSALS[refusal] ?? refusal;
      refresh();
      return undefined;
    },
  });

  const describe = (mark: Mark): string => {
    const layer = layerById().get(mark.layer);
    const area = layer?.areas[mark.area];
    if (!layer || !area) return "";
    if (layer.kind === "classification") return `${layer.label}: ${quote(area.input)}`;
    const shown = layer.applied ? area.output : area.input;
    const other = layer.applied ? area.input : area.output;
    return `${layer.label}, area ${mark.area + 1}: ${quote(shown)}, ${layer.applied ? "was" : "becomes"} ${quote(other)}`;
  };

  const look = async () => {
    const { synced } = await props.library.about(props.session.id());
    setKnown(() => synced);
  };

  // spec: SYN#uploading
  const uploaded = () => {
    const account = props.sync.signedIn();
    const synced = known();
    if (!account || locked()) return undefined;
    if (synced && synced.account !== account) return "Not in the account you're signed in to.";
    // The session isn't reactive, but nothing in it changes without one of these doing so.
    void view();
    void title();
    return props.session.changed() !== synced?.at
      ? "Not uploaded yet."
      : "Uploaded to your account.";
  };

  // spec: SYN#conflicts
  const choose = async (ours: boolean) => {
    setChoosing(true);
    try {
      await props.sync.choose(props.session.id(), ours);
      setMessage(undefined);
    } catch (error) {
      setMessage(error instanceof Error ? error.message : String(error));
    }
    await look();
    setChoosing(false);
  };

  // spec: SYN#writing
  const takeOver = async () => {
    setTaking(true);
    try {
      await props.sync.writing.takeOver();
    } catch {
      setMessage("The server can't be reached, so writing can't be taken over for now.");
    }
    setTaking(false);
  };

  /** The layers here whose text is hidden. */
  const covering = createMemo(() => hiding().filter((l) => layerById().has(l)));
  const selecting = createMemo(() => selection().from !== selection().to);

  onSettled(() => {
    editor = createEditor(host!, {
      document: props.session.id(),
      classified: (from, to) => props.session.classified(from, to),
      styled: (from, to) => props.session.styled(from, to),
      changes(changes: Change[], side, pasted, wanted) {
        const now = Date.now();
        let refusal: string | undefined;
        for (const c of changes) {
          refusal =
            props.session.run((core) => {
              const { from, to, text } = c;
              if (pasted && pasted !== "plain") {
                const { classified, styled, styles } = pasted;
                return core.paste(from, to, text, classified, styled, styles, now, side);
              }
              const formats = text ? Object.entries(wanted) : [];
              if (formats.length === 0 && !pasted) return core.change(from, to, text, now, side);
              const styled = formats.map(([property, value]) => ({
                from: 0,
                to: text.length,
                paragraph: false,
                property,
                value,
              }));
              return core.changeStyled(from, to, text, styled, pasted !== undefined, now, side);
            }) ?? refusal;
        }
        setMessage(refusal ? (REFUSALS[refusal] ?? refusal) : undefined);
        refresh();
      },
      format: (styled) => act((core) => core.format(styled, Date.now())),
      choosing: (to) => setChosen(() => to),
      label: (layer) => layerById().get(layer)?.label ?? "",
      covered: () => setMessage("There's hidden text there. Show it to change it."),
      undo: () => act((core) => core.undo()),
      redo: () => act((core) => core.redo()),
      selection: (from, to) => setSelection({ from, to }),
      colour,
      describe,
    });
    editor.sync(view(), !props.session.locked, props.session.covered(hiding()));
    props.sync.writing.onLocked = (to) => {
      setLocked(to);
      setTaking(false);
      refresh();
      if (!to && !query.matches) editor?.focus();
    };
    setLocked(props.session.locked);
    props.session.onSaving = setSaving;
    props.session.onReplaced = () => {
      setTitle(props.session.title());
      setMessage(undefined);
      refresh();
    };
    void look();
    const unwatch = props.library.watch(look);
    const unwatchDefaults = watchDefaults(() => setByDefault(defaults()));

    const query = matchMedia(NARROW);
    const onQuery = () => setNarrow(query.matches);
    onQuery();
    query.addEventListener("change", onQuery);
    if (!query.matches) editor.focus();

    // On narrow touch screens, swiping left shows the panel and swiping right hides it.
    let start: { x: number; y: number } | undefined;
    const onStart = (e: TouchEvent) => {
      const t = e.touches[0];
      start = e.touches.length === 1 && t ? { x: t.clientX, y: t.clientY } : undefined;
    };
    const onEnd = (e: TouchEvent) => {
      const t = e.changedTouches[0];
      if (!start || !t || !query.matches) return;
      const dx = t.clientX - start.x;
      const dy = t.clientY - start.y;
      start = undefined;
      if (Math.abs(dx) < SWIPE || Math.abs(dx) < 2 * Math.abs(dy)) return;
      setPanelOpen(dx < 0);
    };
    workspace!.addEventListener("touchstart", onStart, { passive: true });
    workspace!.addEventListener("touchend", onEnd, { passive: true });

    return () => {
      unwatch();
      unwatchDefaults();
      props.sync.writing.onLocked = () => {};
      query.removeEventListener("change", onQuery);
      workspace?.removeEventListener("touchstart", onStart);
      workspace?.removeEventListener("touchend", onEnd);
      editor?.destroy();
    };
  });

  const startLayer = (event: SubmitEvent) => {
    event.preventDefault();
    const kind: Kind = newKind() === "transformation" ? "transformation" : "classification";
    const name = newName().trim() || undefined;
    act((core) => core.newLayer(kind, newKind() === "floating", name, Date.now()));
    setNewName("");
  };

  // spec: EDT#declaring-areas
  const declare = (layer: LayerId) => {
    const { from, to } = selection();
    act((core) => core.declare(from, to, layer, Date.now()));
  };

  // spec: EDT#unclassifying
  const unclassify = (layer: LayerId, { from, to } = selection()) =>
    act((core) => core.unclassify(from, to, layer, Date.now()));

  /** The classification layers that what is selected, or the cursor, can be taken out of. */
  const classifying = createMemo(() => {
    const { from, to } = selection();
    const { text, layers } = view();
    const near = from === to ? [Math.max(from - 1, 0), Math.min(to + 1, text.length)] : [from, to];
    const here = props.session.classified(near[0]!, near[1]!).map((c) => c.layer);
    return layers.filter((l) => l.floating && here.includes(l.id));
  });

  const heading = (value: string) =>
    act((core) =>
      core.format([{ ...selection(), paragraph: true, property: "heading", value }], Date.now()),
    );

  // spec: FMT#named-styles
  const nameStyle = () => {
    const given = prompt("Name the style by what it's for, such as “Ship's voice”.")?.trim();
    if (!given) return;
    const { from, to } = selection();
    const selected = lookOf(view(), { from, to }, chosen());
    const refusal = props.session.run((core) => core.nameStyle(undefined, given, selected));
    if (refusal) {
      setMessage(REFUSALS[refusal] ?? refusal);
      return;
    }
    setMessage(undefined);
    refresh();
    const style = String(view().styles.find((n) => n.name === given)!.style);
    if (from !== to) {
      // Its look is the style's from now on, or changing the style wouldn't change it here.
      const styled = [...Object.keys(TEXT).map((property) => [property, ""]), [STYLE, style]].map(
        ([property, value]) => ({ from, to, paragraph: false, property: property!, value: value! }),
      );
      act((core) => core.format(styled, Date.now()));
    } else if (!narrow()) editor?.focus();
  };

  const ownStyle = createMemo(() =>
    Object.fromEntries(view().style.map((s) => [s.setting, s.value])),
  );

  const name = (extension: string) =>
    fileName(shownAs({ title: title(), opening: props.session.opening() }), extension);

  // spec: DOC#export
  const exportText = (without: LayerId[]) => {
    const { extension, type } = FORMS.find((f) => f.extension === form())!;
    const style = Object.entries({ ...byDefault(), ...ownStyle() });
    const settings = style.map(([setting, value]) => ({ setting, value }));
    const text = props.session.export(extension, settings, without);
    if (text === undefined) {
      setMessage(REFUSALS.partlyComputable);
      return;
    }
    download(name(extension), type, text);
  };

  // spec: DOC#document-files
  const saveFile = () => download(name(DOCUMENT_EXTENSION), DOCUMENT_TYPE, props.session.file());

  const rename = (to: string) => {
    props.session.rename(to);
    setTitle(props.session.title());
  };

  return (
    <div class="app">
      <header class="bar">
        <a class="back" href="#" aria-label="All documents">
          <span aria-hidden="true">‹</span>
          <span class="wide"> Documents</span>
        </a>
        <input
          class="title"
          aria-label="Title"
          placeholder={(view(), props.session.opening()) || "Untitled"}
          value={title()}
          readonly={locked()}
          onChange={(e) => rename(e.currentTarget.value)}
          onKeyDown={(e) => {
            if (e.key !== "Enter") return;
            // Or the text would get the line break, having just taken the focus.
            e.preventDefault();
            editor?.focus();
          }}
        />
        <Show when={!dictation.recorder()}>
          <button
            class="record"
            disabled={preview() || locked() || dictation.starting()}
            onClick={() => {
              void dictation.record();
              if (!narrow()) editor?.focus();
            }}
          >
            <span class="light" aria-hidden="true" /> Record
          </button>
        </Show>
        <button disabled={!view().canUndo || locked()} onClick={() => act((core) => core.undo())}>
          Undo
        </button>
        <button disabled={!view().canRedo || locked()} onClick={() => act((core) => core.redo())}>
          Redo
        </button>
        <button
          class="panel-toggle"
          aria-expanded={panelOpen() ? "true" : "false"}
          onClick={() => setPanelOpen((open) => !open)}
        >
          {panelOpen() ? "Text" : "Layers"}
        </button>
      </header>
      <Show when={locked()}>
        <div class="preview-banner" role="status">
          <span>
            This document is being written somewhere else. You can follow along here, or take over.
          </span>
          <button disabled={taking()} onClick={takeOver}>
            {taking() ? "Taking over…" : "Take over"}
          </button>
        </div>
      </Show>
      <Show when={preview()}>
        <div class="preview-banner" role="status">
          <span>
            Preview, read only.
            <Show when={view().hidden.length > 0}>
              {" "}
              {view().hidden.length} {view().hidden.length === 1 ? "passage" : "passages"} can't be
              computed and {view().hidden.length === 1 ? "is" : "are"} hidden.
            </Show>
          </span>
          <button disabled={locked()} onClick={() => act((core) => core.fork())}>
            Fork without unapplied layers
          </button>
          <button disabled={locked()} onClick={() => act((core) => core.leavePreview())}>
            Leave preview
          </button>
        </div>
      </Show>
      <UpdateBanner />
      <Show when={known()?.conflict && !locked()}>
        <div class="preview-banner" role="alert">
          <span>
            This document was also changed on another device. Whichever version you carry on with,
            the other is kept as a separate document.
          </span>
          <button disabled={choosing()} onClick={() => choose(true)}>
            Carry on with this one
          </button>
          <button disabled={choosing()} onClick={() => choose(false)}>
            Carry on with the other
          </button>
        </div>
      </Show>
      <Show when={!saving()}>
        <div class="message" role="alert">
          Your latest changes aren't saved. Ashling keeps trying: leave this open, or save the
          document to a file.
        </div>
      </Show>
      <RecordingBar dictation={dictation} signedIn={props.sync.signedIn() !== undefined} />
      <Show when={message()}>
        <div class="message" role="alert">
          {message()}
        </div>
      </Show>
      <FormatBar
        view={view()}
        selection={selection()}
        chosen={chosen()}
        disabled={preview() || locked()}
        format={(property, value) => {
          editor?.format(property, value);
          editor?.focus();
        }}
        heading={heading}
        nameStyle={nameStyle}
        classifying={classifying()}
        unclassify={unclassify}
        sceneBreak={() => {
          editor?.sceneBreak();
          editor?.focus();
        }}
      />
      <main class={["workspace", { "panel-open": panelOpen() }]} ref={(el) => (workspace = el)}>
        <div
          class={["editor", ...styleClasses(view().style, byDefault())]}
          ref={(el) => (host = el)}
          inert={narrow() && panelOpen()}
        />
        <aside class="panel" inert={narrow() && !panelOpen()}>
          <section>
            <h2>New layer</h2>
            <form class="new-layer" onSubmit={startLayer}>
              <select
                value={newKind()}
                onChange={(e) => setNewKind(e.currentTarget.value as NewKind)}
              >
                <option value="transformation">Transformation</option>
                <option value="fixed">Fixed classification</option>
                <option value="floating">Floating classification</option>
              </select>
              <input
                placeholder="Name (optional)"
                value={newName()}
                onInput={(e) => setNewName(e.currentTarget.value)}
              />
              <button disabled={locked()}>Start</button>
            </form>
          </section>
          <section>
            <h2>Layers</h2>
            <Show when={view().layers.length === 0}>
              <p class="hint">Type to start the first layer.</p>
            </Show>
            <ol class="layers">
              <For each={view().layers.toReversed()} keyed={(l) => l.id}>
                {(layer) => (
                  <li class={{ active: layer().active }} style={{ "--c": colour(layer().id) }}>
                    <div class="layer-head">
                      <span class="swatch" />
                      <input
                        class="label"
                        aria-label="Layer name"
                        maxlength={100}
                        value={layer().label}
                        disabled={locked()}
                        onKeyDown={(e) => {
                          if (e.key !== "Enter") return;
                          // That gives the focus to the text, which the key isn't for.
                          e.preventDefault();
                          e.currentTarget.blur();
                        }}
                        onChange={(e) => {
                          const to = e.currentTarget.value.trim() || undefined;
                          act((core) => core.renameLayer(layer().id, to));
                          e.currentTarget.value = layer().label;
                        }}
                      />
                      <Show when={layer().active}>
                        <span class="tag">active</span>
                      </Show>
                    </div>
                    <div class="layer-meta">
                      {stateLabel(layer())}, {layer().areas.length}{" "}
                      {layer().areas.length === 1 ? "area" : "areas"}
                      <Show when={layer().formatted > 0}>, {layer().formatted} formatted</Show>
                      <Show when={layer().origin !== undefined}>
                        , replayed from {layer().originLabel}
                      </Show>
                    </div>
                    <div class="layer-controls">
                      <Show when={layer().kind === "transformation"}>
                        <label>
                          <input
                            type="checkbox"
                            checked={layer().applied}
                            disabled={locked()}
                            onChange={(e) => {
                              const checked = e.currentTarget.checked;
                              act((core) => core.setState(layer().id, checked, layer().shown));
                            }}
                          />
                          applied
                        </label>
                      </Show>
                      <label>
                        <input
                          type="checkbox"
                          checked={layer().shown}
                          disabled={locked()}
                          onChange={(e) => {
                            const checked = e.currentTarget.checked;
                            act((core) => core.setState(layer().id, layer().applied, checked));
                          }}
                        />
                        marked
                      </label>
                      <Show when={layer().kind === "classification"}>
                        <label>
                          <input
                            type="checkbox"
                            checked={!hiding().includes(layer().id)}
                            onChange={(e) => hide(layer().id, !e.currentTarget.checked)}
                          />
                          text shown
                        </label>
                      </Show>
                      <Show
                        when={
                          layer().kind === "classification" && (layer().floating || layer().active)
                        }
                      >
                        <button
                          disabled={preview() || !selecting() || locked()}
                          onClick={() => declare(layer().id)}
                        >
                          Classify selection
                        </button>
                        <Show when={layer().areas.length > 0}>
                          <button
                            disabled={preview() || locked()}
                            onClick={() =>
                              unclassify(layer().id, { from: 0, to: view().text.length })
                            }
                          >
                            Unclassify all
                          </button>
                        </Show>
                      </Show>
                    </div>
                  </li>
                )}
              </For>
            </ol>
          </section>
          <RecordingsSection
            dictation={dictation}
            blocked={preview() || locked()}
            signedIn={props.sync.signedIn() !== undefined}
          />
          <NamedStyles
            styles={view().styles}
            disabled={locked()}
            define={(...style) => act((core) => core.nameStyle(...style))}
            remove={(named) => {
              if (
                !confirm(`Remove the style “${named.name}”? Text that has it will show without it.`)
              ) {
                return;
              }
              act((core) => core.removeStyle(named.style));
            }}
            add={nameStyle}
          />
          <section>
            <h2>Document</h2>
            <StyleSettings
              style={ownStyle()}
              defaults={byDefault()}
              disabled={locked()}
              set={(setting, value) => act((core) => core.setStyle(setting, value))}
            />
          </section>
          <section class="saving">
            <h2>Save and export</h2>
            <div class="files">
              <select
                aria-label="Export as"
                value={form()}
                onChange={(e) => setForm(e.currentTarget.value)}
              >
                <For each={FORMS}>
                  {({ extension, name: called }) => <option value={extension}>{called}</option>}
                </For>
              </select>
              <button disabled={view().hidden.length > 0} onClick={() => exportText([])}>
                Export
              </button>
              <Show when={covering().length > 0}>
                <button disabled={view().hidden.length > 0} onClick={() => exportText(covering())}>
                  Export without hidden text
                </button>
              </Show>
            </div>
            <div class="files">
              <button onClick={saveFile}>Save to file</button>
            </div>
            <Show when={uploaded()}>
              <p class="hint">{uploaded()}</p>
            </Show>
          </section>
        </aside>
      </main>
    </div>
  );
}
