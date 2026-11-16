<script>
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";

  let s = $state(null);
  let keyInput = $state("");
  let msg = $state("");
  const mac = navigator.platform.toLowerCase().includes("mac");
  const load = async () => (s = await invoke("get_settings"));
  onMount(load);

  let hasKey = $derived(s ? (s.provider === "google" ? s.has_google : s.has_claude) : false);
  const pick = (v) => async () => { await invoke("set_setting", { key: "provider", value: v }); await load(); };
  async function saveKey() {
    const ok = await invoke("set_api_key", { provider: s.provider, key: keyInput });
    keyInput = ""; msg = ok ? "" : "Couldn't save the key"; await load();
  }
  const pretty = (h) => h.replace("Command", mac ? "⌘" : "Win").replace("Alt", mac ? "⌥" : "Alt").replace("Control", mac ? "⌃" : "Ctrl").replace("Shift", mac ? "⇧" : "Shift").replaceAll("+", mac ? "" : "+");
  const done = () => invoke("welcome_done");
  const BR = "M195 40Q195 36 199 36L207 36Q211 36 211 40C214 120 252 166 338 166Q342 166 342 170L342 182Q342 186 338 186L199 186Q195 186 195 182Z";
</script>

{#if s}
  <div class="set">
    <svg class="set-mark" viewBox="30 28 320 328" aria-hidden="true"><path d={BR} /><path transform="rotate(180 190 192)" d={BR} /></svg>
    <h1>Select text. Read it in your language.</h1>
    <p class="sub">Lingo sits at the edge of your screen and translates whatever you select, in any app.</p>

    <ul class="steps">
      <li><kbd>1</kbd><span>Select text anywhere.</span></li>
      <li><kbd>2</kbd><span>Click the glass orb, or press <b>{pretty(s.hotkey)}</b>.</span></li>
      <li><kbd>3</kbd><span>Click it with nothing selected to arm it. It then translates each selection until you press Esc.</span></li>
    </ul>

    <div class="try" lang="ta">இன்று வானிலை நன்றாக உள்ளது. நாளை சந்திப்போம்!
      <small>Try it yourself: select this sentence, then press {pretty(s.hotkey)}.</small></div>

    <div class="group" style="margin-top:14px">
      <span class="lbl">Translate with</span>
      <div class="seg" role="group" aria-label="Translation provider">
        <button class:on={s.provider === "google"} onclick={pick("google")}>Google</button>
        <button class:on={s.provider === "claude"} onclick={pick("claude")}>Claude</button>
      </div>
      <div class="row" style="margin-top:10px">
        <input class="field grow" id="key" type="password" autocomplete="off" aria-label="API key" placeholder={hasKey ? "Key saved" : "Paste your own API key"} bind:value={keyInput} />
        <button class="btn primary" onclick={saveKey} disabled={!keyInput.trim()}>Save</button>
      </div>
      {#if hasKey}<div class="ok" style="margin-top:6px">Key stored in your system keychain.</div>{/if}
      {#if msg}<div class="bad" role="alert">{msg}</div>{/if}
      <p class="note" style="margin:10px 0 0"><b>Privacy.</b> Lingo collects nothing. The selected text goes straight from this device to the provider you pick, under their terms. Prefer zero network? Download the offline pack later in Settings.</p>
    </div>

    <button class="btn primary wide" onclick={done}>{hasKey ? "Start using Lingo" : "Skip for now"}</button>
  </div>
{/if}
