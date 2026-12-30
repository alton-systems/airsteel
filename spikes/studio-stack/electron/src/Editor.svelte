<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
<script lang="ts">
  import { defaultKeymap, history, historyKeymap } from "@codemirror/commands";
  import {
    bracketMatching,
    HighlightStyle,
    StreamLanguage,
    syntaxHighlighting,
  } from "@codemirror/language";
  import { Compartment, EditorState, StateEffect, StateField } from "@codemirror/state";
  import {
    Decoration,
    type DecorationSet,
    drawSelection,
    EditorView,
    highlightActiveLine,
    keymap,
    lineNumbers,
  } from "@codemirror/view";
  import { tags } from "@lezer/highlight";
  import { vim } from "@replit/codemirror-vim";
  import { onMount } from "svelte";
  import { findPatterns } from "./score";

  let { text = $bindable(), step }: { text: string; step: number } = $props();
  let host: HTMLDivElement;
  let view: EditorView | undefined;

  export function replace(from: number, to: number, insert: string) {
    view?.dispatch({ changes: { from, to, insert }, userEvent: "input.knob" });
  }

  const setStep = StateEffect.define<number>();
  const hit = Decoration.mark({ class: "step-hit" });
  const rest = Decoration.mark({ class: "step-rest" });

  type Playing = { step: number; marks: DecorationSet };

  function mark(state: EditorState, step: number): Playing {
    if (step < 0) return { step, marks: Decoration.none };
    const marks = findPatterns(state.doc.toString()).map(({ offsets, steps }) => {
      const i = step % offsets.length;
      return (steps[i] === "." ? rest : hit).range(offsets[i], offsets[i] + 1);
    });
    return { step, marks: Decoration.set(marks) };
  }

  const playing = StateField.define<Playing>({
    create: (state) => mark(state, -1),
    update(value, tr) {
      const effect = tr.effects.find((e) => e.is(setStep));
      if (!effect && !tr.docChanged) return value;
      return mark(tr.state, effect ? effect.value : value.step);
    },
    provide: (field) => EditorView.decorations.from(field, (value) => value.marks),
  });

  const lisp = StreamLanguage.define({
    token(stream) {
      if (stream.eatSpace()) return null;
      if (stream.match(/^;.*/)) return "comment";
      if (stream.match(/^"[^"]*"?/)) return "string";
      if (stream.match(/^\d+(\.\d+)?/)) return "number";
      if (stream.match(/^:[\w-]+/)) return "propertyName";
      if (stream.match(/^\((score|track|mix)\b/)) return "keyword";
      if (stream.match(/^'[\w-]+/)) return "atom";
      stream.next();
      return null;
    },
  });
  const colours = HighlightStyle.define([
    { tag: tags.comment, color: "#5c6f7b", fontStyle: "italic" },
    { tag: tags.string, color: "#9fc7bd" },
    { tag: tags.number, color: "#d49a4a" },
    { tag: tags.propertyName, color: "#8a9ba6" },
    { tag: tags.keyword, color: "#2dd4bf" },
    { tag: tags.atom, color: "#a78bfa" },
  ]);
  const theme = EditorView.theme(
    {
      "&": { height: "760px", width: "640px", background: "#0a0f14", color: "#d6e4ea" },
      "&.cm-focused": { outline: "none" },
      ".cm-scroller": { font: "14px/22px var(--mono)", fontVariantLigatures: "none" },
      ".cm-gutters": { background: "#0a0f14", color: "#3b4a55", border: "none" },
      ".cm-activeLine, .cm-activeLineGutter": { background: "#10181f" },
      "&.cm-focused .cm-cursor": { borderLeft: "2px solid #2dd4bf" },
      "&.cm-focused .cm-selectionBackground, .cm-selectionBackground": {
        background: "#1d4a4a !important",
      },
      ".step-hit": { background: "#86efac", borderRadius: "2px" },
      // The string's own colour is on a span inside.
      ".step-hit, .step-hit *": { color: "#0a0f14" },
      ".step-rest": { background: "#26323c", borderRadius: "2px" },
    },
    { dark: true },
  );

  const vimMode = new Compartment();
  let vimOn = false;
  const toggleVim = () => {
    vimOn = !vimOn;
    view?.dispatch({ effects: vimMode.reconfigure(vimOn ? vim({ status: true }) : []) });
    return true;
  };

  onMount(() => {
    view = new EditorView({
      parent: host,
      state: EditorState.create({
        doc: text,
        extensions: [
          vimMode.of([]),
          lineNumbers(),
          history(),
          drawSelection(),
          bracketMatching(),
          highlightActiveLine(),
          lisp,
          syntaxHighlighting(colours),
          playing,
          theme,
          keymap.of([{ key: "F2", run: toggleVim }, ...defaultKeymap, ...historyKeymap]),
          EditorView.updateListener.of((update) => {
            if (update.docChanged) text = update.state.doc.toString();
          }),
        ],
      }),
    });
    return () => view?.destroy();
  });

  $effect(() => view?.dispatch({ effects: setStep.of(step) }));
</script>

<div class="editor" bind:this={host}></div>

<style>
  .editor {
    grid-row: span 2;
    border-right: 1px solid var(--line);
    overflow: hidden;
  }
</style>
