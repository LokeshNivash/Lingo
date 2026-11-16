<script>
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { getVersion } from "@tauri-apps/api/app";
  let version = $state("");
  getVersion().then((v) => (version = v)).catch(() => {});

  let s = $state(null);
  let langs = $state([]);
  let keyInput = $state("");
  let msg = $state("");
  let recording = $state(false);
  const mac = navigator.platform.toLowerCase().includes("mac");

  const load = async () => { s = await invoke("get_settings"); pack = await invoke("pack_status"); };
  onMount(() => {
    (async () => { langs = await invoke("languages"); await load(); })();
    const un = listen("pack-progress", (e) => { prog = e.payload; });
    return () => un.then((f) => f());
  });

  // Offline pack (optional ~550 MB download, only when the user clicks)
  let pack = $state(null);
  let prog = $state(null);
  let downloading = $state(false);
  const mb = (b) => Math.round(b / 1e6) + " MB";
  async function download() {
    downloading = true; msg = ""; prog = null;
    try { await invoke("pack_download"); } catch (e) { msg = e === "cancelled" ? "Download cancelled" : "Download failed: " + e; }
    downloading = false; prog = null; await load();
  }
  async function removePack() { await invoke("pack_delete"); await load(); }

  async function set(key, value) {
    if (!(await invoke("set_setting", { key, value }))) msg = "Couldn't save that setting";
    await load();
    if (key === "theme") document.documentElement.dataset.theme = value === "system" ? "" : value;
  }
  let hasKey = $derived(s ? (s.provider === "google" ? s.has_google : s.has_claude) : false);
  async function saveKey() {
    const ok = await invoke("set_api_key", { provider: s.provider, key: keyInput });
    keyInput = ""; msg = ok ? "" : "Couldn't save the key"; await load();
  }
  async function delKey() { await invoke("delete_api_key", { provider: s.provider }); await load(); }
  async function toggleLogin() { if (!(await invoke("set_autostart", { on: !s.autostart }))) msg = "Open at login only works in the installed app, not in a development build"; await load(); }

  // Hotkey recorder: modifiers + one key, converted to the plugin's syntax.
  const CODE = (e) => {
    if (/^Key[A-Z]$/.test(e.code)) return e.code.slice(3);
    if (/^Digit\d$/.test(e.code)) return e.code.slice(5);
    if (/^F\d{1,2}$/.test(e.code) || ["Space", "Enter", "Tab"].includes(e.code)) return e.code;
    return null;
  };
  async function onKey(e) {
    if (!recording) return;
    e.preventDefault();
    if (e.key === "Escape") { recording = false; return; }
    const key = CODE(e);
    if (!key) return;
    const mods = [e.altKey && "Alt", e.ctrlKey && "Control", e.metaKey && "Command", e.shiftKey && "Shift"].filter(Boolean);
    if (!mods.length) { msg = "Use at least one modifier key"; return; }
    recording = false;
    const hk = [...mods, key].join("+");
    msg = (await invoke("set_hotkey", { hotkey: hk })) ? "" : "That shortcut is unavailable";
    await load();
  }
  const pretty = (h) => h.replace("Command", mac ? "⌘" : "Win").replace("Alt", mac ? "⌥" : "Alt").replace("Control", mac ? "⌃" : "Ctrl").replace("Shift", mac ? "⇧" : "Shift").replaceAll("+", mac ? "" : "+");
</script>

<svelte:window onkeydown={onKey} />

{#if s}
  <div class="set">
    <h1>Settings</h1>
    <p class="sub">Everything stays on this Mac. Nothing is collected.</p>

    <div class="group">
      <span class="lbl">Translate with</span>
      <div class="seg" role="group" aria-label="Translation provider">
        <button class:on={s.provider === "google"} onclick={() => set("provider", "google")}>Google</button>
        <button class:on={s.provider === "claude"} onclick={() => set("provider", "claude")}>Claude</button>
        <button class:on={s.provider === "offline"} disabled={!pack?.installed && s.provider !== "offline"} onclick={() => set("provider", "offline")} title={pack?.installed ? "" : "Download the offline pack below first"}>Offline</button>
      </div>
      {#if s.provider !== "offline"}
        <div class="row" style="margin-top:12px">
          <input class="field grow" id="key" type="password" autocomplete="off" aria-label="API key" placeholder={hasKey ? "Key saved. Paste a new one to replace" : "Paste your API key"} bind:value={keyInput} />
          <button class="btn primary" onclick={saveKey} disabled={!keyInput.trim()}>Save</button>
          {#if hasKey}<button class="btn" onclick={delKey}>Delete</button>{/if}
        </div>
        {#if hasKey}<div class="ok" style="margin-top:6px">Key stored in your system keychain.</div>{:else}<div class="bad">No key yet. Paste one to start translating.</div>{/if}
      {:else}
        <p class="note" style="margin:10px 0 0">Offline needs no key and sends nothing over the network{s.ocr_cloud ? ", except screenshot reading, which you turned on below" : ""}.</p>
      {/if}
    </div>

    <div class="group">
      <span class="lbl">Offline pack · English ↔ Tamil, Telugu, Hindi, Kannada</span>
      {#if pack && !pack.supported}
        <div class="note">Not available on this platform yet. It needs an Apple Silicon Mac or 64-bit Windows.</div>
      {:else if pack?.installed}
        <div class="row split"><span class="ok">Installed · {mb(pack.total_bytes)}. Works with no internet.</span><button class="btn" onclick={removePack}>Delete</button></div>
      {:else}
        <div class="note">Translate on this device with no network. One-time download of about {pack ? mb(pack.total_bytes - pack.present_bytes) : "550 MB"} from Hugging Face and GitHub, checksum verified.</div>
        <div class="row" style="margin-top:10px">
          {#if downloading}
            <div class="bar" aria-hidden="true"><i style="transform:scaleX({prog && prog.total ? prog.done / prog.total : 0})"></i></div>
            <button class="btn" onclick={() => invoke("pack_cancel")}>Cancel</button>
          {:else}
            <button class="btn primary wide" onclick={download}>Download offline pack</button>
          {/if}
        </div>
        {#if downloading && prog}<div class="note" style="margin-top:6px">{mb(prog.done)} of {mb(prog.total)}</div>{/if}
      {/if}
    </div>

    <div class="group">
      <div class="opt">
        <div class="grow"><b>Default language</b><div class="hint">What you translate into.</div></div>
        <select style="width:150px" aria-label="Default target language" value={s.target} onchange={(e) => set("target", e.target.value)}>
          {#each langs as [c, n]}<option value={c}>{n}</option>{/each}
        </select>
      </div>
      <div class="opt">
        <div class="grow"><b>Shortcut</b><div class="hint">Translates the selected text.</div></div>
        <button class="keys" class:rec={recording} onclick={() => (recording = true)} aria-label="Change shortcut">
          {recording ? "Press new shortcut · Esc cancels" : pretty(s.hotkey)}
        </button>
      </div>
      <div class="opt">
        <div class="grow"><b>Appearance</b></div>
        <div class="seg" style="width:210px" role="group" aria-label="Theme">
          <button class:on={s.theme === "system"} onclick={() => set("theme", "system")}>Auto</button>
          <button class:on={s.theme === "light"} onclick={() => set("theme", "light")}>Light</button>
          <button class:on={s.theme === "dark"} onclick={() => set("theme", "dark")}>Dark</button>
        </div>
      </div>
      <div class="opt">
        <div class="grow"><b>Open at login</b><div class="hint">Starts quietly in the menu bar.</div></div>
        <button class="switch" role="switch" aria-checked={s.autostart} aria-label="Open at login" onclick={toggleLogin}><i></i></button>
      </div>
      <div class="opt">
        <div class="grow"><b>Read Indic text in screenshots with Claude</b>
          <div class="hint">Apple and Windows OCR can't read Tamil, Telugu, Kannada or Hindi. When on, only the cropped image goes to Anthropic with your Claude key, whichever provider translates. Needs a Claude key.</div></div>
        <button class="switch" role="switch" aria-checked={s.ocr_cloud} aria-label="Read Indic text with Claude" disabled={!s.has_claude} onclick={() => set("ocr_cloud", String(!s.ocr_cloud))}><i></i></button>
      </div>
    </div>

    {#if msg}<div class="bad" role="alert" style="margin:0 4px 10px">{msg}</div>{/if}
    <p class="note" style="margin:14px 4px 0">When you translate, the selected text goes straight from this device to the provider you chose, under their terms. No accounts, analytics or crash reports. Your key stays in the system keychain.</p>
    <div class="foot">Lingo {version} · never checks for updates</div>
  </div>
{/if}
