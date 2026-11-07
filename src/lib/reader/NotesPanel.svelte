<script lang="ts">
  import { rs } from "$lib/reader/strings";
  import type { Note } from "$lib/api";
  import { when } from "$lib/format";

  interface Props {
    title: string;
    lang: string;
    notes: Note[];
    /** Where a new note would go: "第一章 · 34%". */
    here: string;
    placeOf: (note: Note) => string;
    /** Text to start the new note with (a quote from the page). */
    seed?: string;
    onsave: (text: string) => Promise<boolean>;
    /** Changes a note's text (or a highlight's note); false if it couldn't be saved. */
    onedit: (note: Note, text: string) => Promise<boolean>;
    onjump: (note: Note) => void;
    ondelete: (note: Note) => void;
    onclose: () => void;
  }
  let { title, lang, notes, here, placeOf, seed = "", onsave, onedit, onjump, ondelete, onclose }: Props = $props();

  // svelte-ignore state_referenced_locally
  let draft = $state(seed);
  let saving = $state(false);
  /** The note being edited, and its text so far. */
  let editing = $state<{ id: number; text: string } | null>(null);

  async function saveEdit(note: Note) {
    // A note is its text, so it can't be emptied (delete it instead); a highlight's note can.
    if (!editing || saving || (note.kind === "note" && !editing.text.trim())) return;
    saving = true;
    if (await onedit(note, editing.text.trim())) editing = null;
    saving = false;
  }

  function editKeys(e: KeyboardEvent, note: Note) {
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      saveEdit(note);
    } else if (e.key === "Escape") {
      // Leaves editing without closing the panel.
      e.preventDefault();
      e.stopPropagation();
      editing = null;
    }
  }

  const summary = $derived(
    rs.s.notesSummary(
      notes.filter((x) => x.kind === "note").length,
      notes.filter((x) => x.kind === "bookmark").length,
      notes.filter((x) => x.kind === "highlight").length,
    ),
  );

  async function save() {
    const text = draft.trim();
    if (!text || saving) return;
    saving = true;
    if (await onsave(text)) draft = "";
    saving = false;
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      save();
    }
  }
</script>

<aside class="sheet notes" aria-labelledby="notes-title">
  <div class="sheet-head">
    <h2 id="notes-title">{rs.s.notes}</h2>
    <button type="button" class="icon-btn" aria-label={rs.s.closeNotes} onclick={onclose} style="margin-left: auto">
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
    </button>
  </div>
  <span class="book" {lang}>{title}</span>

  <label class="draft">
    <span class="eyebrow">{rs.s.newNote}</span>
    <!-- svelte-ignore a11y_autofocus -->
    <textarea bind:value={draft} placeholder={rs.s.notePlaceholder} rows="4" {onkeydown} autofocus></textarea>
  </label>
  <div class="save">
    <span class="here" {lang}>{here}</span>
    <button type="button" class="gel green" disabled={!draft.trim() || saving} onclick={save} title={rs.s.saveNoteKey}>{rs.s.saveNote}</button>
  </div>

  <div class="list">
    <span class="eyebrow">{summary}</span>
    {#each notes as note (note.id)}
      <article class:bookmark={note.kind === "bookmark"}>
        {#if note.kind === "highlight"}
          <p class="excerpt" {lang}><mark class="hl-{note.color}">{note.quote}</mark></p>
        {/if}
        {#if editing?.id === note.id}
          <!-- svelte-ignore a11y_autofocus -->
          <textarea class="edit" bind:value={editing.text} rows="3" aria-label={rs.s.editNote} onkeydown={(e) => editKeys(e, note)} autofocus></textarea>
          <div class="edit-actions">
            <button type="button" class="gel small" onclick={() => (editing = null)}>{rs.s.cancel}</button>
            <button type="button" class="gel green small" disabled={saving || (note.kind === "note" && !editing.text.trim())} onclick={() => saveEdit(note)}>{rs.s.save}</button>
          </div>
        {:else if note.kind === "note" || (note.kind === "highlight" && note.text)}
          <p class="text">{note.text}</p>
        {:else if note.kind === "bookmark"}
          <p class="excerpt" {lang}>
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6.5 3.5h11v17L12 16.5l-5.5 4z" /></svg>
            {note.excerpt || rs.s.bookmark}
          </p>
        {/if}
        <div class="meta">
          <button type="button" class="place" {lang} title={rs.s.goToPage} onclick={() => onjump(note)}>{placeOf(note)}</button>
          <span>· {when(note.createdAt)}</span>
          {#if note.kind !== "bookmark" && editing?.id !== note.id}
            <button
              type="button"
              class="icon-btn edit-btn"
              aria-label={note.kind === "highlight" && !note.text ? rs.s.addToHighlight : rs.s.editNote}
              title={note.kind === "highlight" && !note.text ? rs.s.addToHighlight : rs.s.editNote}
              onclick={() => (editing = { id: note.id, text: note.text })}
            >
              <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 20h4L19 9l-4-4L4 16zM13.5 6.5l4 4" /></svg>
            </button>
          {/if}
          <button
            type="button"
            class="icon-btn delete"
            aria-label={note.kind === "bookmark" ? rs.s.removeBookmark : rs.s.deleteNote}
            title={note.kind === "bookmark" ? rs.s.removeBookmark : rs.s.deleteNote}
            onclick={() => ondelete(note)}
          >
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 7h14M10 7V4.5h4V7M7 7l1 13h8l1-13" /></svg>
          </button>
        </div>
      </article>
    {/each}
  </div>
</aside>

<style>
  .notes {
    z-index: 61;
    gap: 14px;
  }
  .book {
    margin-top: -8px;
    font-family: var(--serif-ja);
    font-weight: 700;
    font-size: 16px;
  }
  .draft {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  textarea {
    resize: vertical;
    min-height: 96px;
    padding: 10px 12px;
    border-radius: 12px;
    border: 1px solid #9cc8e4;
    background: linear-gradient(180deg, #ffffff, #f4fafe);
    box-shadow: inset 0 1px 3px rgba(0, 50, 90, 0.12);
    font: inherit;
    color: var(--ink);
    line-height: 1.5;
  }
  .save {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .save .gel {
    margin-left: auto;
  }
  .here {
    display: inline-flex;
    align-items: center;
    min-width: 0;
    height: 28px;
    padding: 0 10px;
    border-radius: 999px;
    font-size: 12px;
    font-weight: 700;
    color: #0b3a5c;
    background: #e1f3fc;
    border: 1px solid #a9d5ee;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .edit {
    min-height: 72px;
    margin-right: 6px;
  }
  .edit-actions {
    display: flex;
    justify-content: flex-end;
    gap: 6px;
    margin-right: 6px;
  }
  .edit-btn {
    margin-left: auto;
  }
  .edit-btn + .delete {
    margin-left: 0;
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  article {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 10px 6px 4px 12px;
    border-radius: 12px;
    background: rgba(255, 255, 255, 0.78);
    border: 1px solid rgba(255, 255, 255, 0.95);
    box-shadow: 0 2px 6px rgba(3, 58, 104, 0.08);
  }
  .text,
  .excerpt {
    margin: 0 6px 0 0;
    font-size: 14px;
    line-height: 1.55;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .excerpt {
    font-family: var(--serif-ja);
    color: #3b3125;
  }
  .excerpt svg {
    width: 14px;
    height: 14px;
    vertical-align: -2px;
    fill: #e2442a;
  }
  .meta {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 12px;
    color: #31506a;
  }
  .place {
    padding: 0;
    border: 0;
    background: none;
    color: #0a5f9e;
    font-weight: 600;
    cursor: pointer;
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .delete {
    margin-left: auto;
    width: 32px;
    height: 32px;
  }
  .delete svg {
    width: 16px;
    height: 16px;
  }

  :global(:root[data-theme="teatime"]) {
    textarea {
      border: 2px solid #d6b77b;
      background: #fff8e8;
      box-shadow: inset 0 2px 3px rgba(110, 70, 25, 0.15);
    }
    .here {
      color: var(--tt-tea);
      background: var(--tt-oat);
      border: 1.5px solid #d6b77b;
    }
    article {
      background: #fff8e8;
      border: 2px solid var(--tt-dimple);
      box-shadow: none;
    }
    .excerpt {
      color: var(--tt-tea);
    }
    .excerpt svg {
      fill: var(--tt-jam);
    }
    .meta {
      color: var(--tt-milky);
    }
    .place {
      color: var(--tt-jam);
    }
  }
</style>
