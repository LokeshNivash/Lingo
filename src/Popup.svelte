<script>
  import { invoke } from "@tauri-apps/api/core";
  import { onMount, tick } from "svelte";

  const PRIMARY = ["en", "ta", "te", "hi", "kn"];
  let d = $state(null); // { text, detected, target }
  let langs = $state([]); // [code, name][]
  let busy = $state(false);
  let err = $state("");
  let more = $state(false);
  let q = $state("");
  let copied = $state(false);
  let speaking = $state(false);
  let voices = $state([]);
  let shown = $state(false);
  let card = $state();

  const FIX = {
    nokey: "No API key set", badkey: "API key rejected", ratelimit: "Rate limited, try again",
    network: "No network connection", nopack: "Offline pack not installed. Download it in Settings", unsupported: "Offline can only translate English, Tamil, Telugu, Hindi and Kannada", empty: "Nothing to translate", error: "Translation failed",
  };
  const name = (c) => langs.find(([k]) => k === c)?.[1] ?? c;
  const base = (c) => c.split("-")[0].toLowerCase();
  let canSpeak = $derived(!!d && voices.some((v) => v.lang.toLowerCase().startsWith(base(d.target))));
  let canSwap = $derived(!!d && !!d.detected && langs.some(([k]) => k === d.detected));
  let others = $derived(
    langs.filter(([c, n]) => !PRIMARY.includes(c) && (n + c).toLowerCase().includes(q.trim().toLowerCase())),
  );
  let targetIsOther = $derived(!!d && !PRIMARY.includes(d.target));

  const BR = "M195 40Q195 36 199 36L207 36Q211 36 211 40C214 120 252 166 338 166Q342 166 342 170L342 182Q342 186 338 186L199 186Q195 186 195 182Z";
  const close = () => invoke("popup_close");

  async function apply(p) {
    busy = true; err = ""; more = false; q = "";
    speechSynthesis.cancel(); speaking = false;
    const r = await p.catch(() => ({ status: "error" }));
    if (r.status === "ok") d = { text: r.text, detected: r.detected, target: r.target, offline: r.offline };
    else err = FIX[r.status] ?? FIX.error;
    busy = false;
  }
  const pick = (code) => code !== d.target && apply(invoke("translate_selection", { target: code }));
  const swap = () => apply(invoke("swap_translation"));

  async function copy() {
    try { await navigator.clipboard.writeText(d.text); copied = true; setTimeout(() => (copied = false), 1200); }
    catch { err = "Couldn't copy"; }
  }
  function speak() {
    if (speechSynthesis.speaking) { speechSynthesis.cancel(); speaking = false; return; }
    const u = new SpeechSynthesisUtterance(d.text);
    u.lang = d.target;
    u.voice = voices.find((v) => v.lang.toLowerCase().startsWith(base(d.target))) ?? null;
    u.onend = u.onerror = () => (speaking = false);
    speaking = true;
    speechSynthesis.speak(u);
  }

  onMount(() => {
    const loadVoices = () => (voices = speechSynthesis.getVoices());
    loadVoices();
    speechSynthesis.addEventListener("voiceschanged", loadVoices);
    const onKey = (e) => { if (e.key === "Escape") close(); };
    window.addEventListener("keydown", onKey);
    // Window height follows the card; the first report also shows the window.
    const ro = new ResizeObserver(() => {
      if (card) invoke("popup_fit", { height: Math.ceil(card.getBoundingClientRect().height) });
    });
    (async () => {
      [d, langs] = await Promise.all([invoke("popup_data"), invoke("languages")]);
      if (!d) return close();
      await tick();
      ro.observe(card);
      requestAnimationFrame(() => requestAnimationFrame(() => { shown = true; card?.focus({ preventScroll: true }); }));
    })();
    return () => { ro.disconnect(); speechSynthesis.cancel(); window.removeEventListener("keydown", onKey); };
  });
</script>

{#if d}
  <div class="card" class:shown bind:this={card} role="dialog" aria-label="Translation" tabindex="-1">
    <div class="meta">
      <span>{d.detected ? name(d.detected) : "Auto"} &rarr; {name(d.target)}{#if d.offline}<span class="off">offline</span>{/if}</span>
      <button class="x" onclick={close} aria-label="Close">
        <svg viewBox="0 0 24 24"><path d="M6 6l12 12M18 6L6 18" /></svg>
      </button>
    </div>

    <div class="text" class:dim={busy} lang={d.target}>{d.text}</div>
    {#if busy}<div class="busy" aria-label="Translating"><svg class="pm" viewBox="30 28 320 328" aria-hidden="true"><g class="a"><path d={BR} /></g><g class="b"><path transform="rotate(180 190 192)" d={BR} /></g></svg></div>{/if}
    {#if err}<div class="err" role="alert">{err}</div>{/if}

    <div class="chips" role="group" aria-label="Target language">
      {#each PRIMARY as c, i}
        <button class="chip" style="--i:{i}" class:on={d.target === c} onclick={() => pick(c)}>{name(c)}</button>
      {/each}
      <button class="chip" style="--i:{PRIMARY.length}" class:on={targetIsOther} onclick={() => (more = !more)} aria-expanded={more}>
        {targetIsOther ? name(d.target) : "More"} &#9662;
      </button>
    </div>

    {#if more}
      <div class="more">
        <!-- svelte-ignore a11y_autofocus -->
        <input placeholder="Search languages" bind:value={q} autofocus autocomplete="off" autocorrect="off" autocapitalize="off" spellcheck="false" />
        <div class="list">
          {#each others as [c, n]}
            <button class="item" class:on={d.target === c} onclick={() => pick(c)}>{n}</button>
          {:else}
            <div class="none">No match</div>
          {/each}
        </div>
      </div>
    {/if}

    <div class="actions">
      <button class="act" onclick={copy}>
        <svg viewBox="0 0 24 24"><rect x="9" y="9" width="11" height="11" rx="2" /><path d="M5 15V6a2 2 0 0 1 2-2h9" /></svg>
        {copied ? "Copied" : "Copy"}
      </button>
      <button class="act" onclick={speak} disabled={!canSpeak} title={canSpeak ? "" : "No system voice for this language"}>
        <svg viewBox="0 0 24 24"><path d="M4 9v6h4l5 4V5L8 9z" /><path d="M16.5 8.5a5 5 0 0 1 0 7" /></svg>
        {speaking ? "Stop" : "Speak"}
      </button>
      <button class="act" onclick={swap} disabled={!canSwap} title={canSwap ? "Translate back" : "Source language unknown"}>
        <svg viewBox="0 0 24 24"><path d="M7 4L3 8l4 4M3 8h14M17 20l4-4-4-4M21 16H7" /></svg>
        Swap
      </button>
    </div>
  </div>
{/if}
