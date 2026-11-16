<script>
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";

  const THRESHOLD = 4; // px of pointer travel before a press becomes a drag
  let down = null; // { x, y, dragging }
  let dragging = $state(false);
  let settle = $state(false);
  let state = $state("idle"); // idle | busy | empty | error | armed | done
  let tip = $state("Translate selection");
  // one bracket of the mark (the other is this rotated 180° about the centre)
  const BR = "M195 40Q195 36 199 36L207 36Q211 36 211 40C214 120 252 166 338 166Q342 166 342 170L342 182Q342 186 338 186L199 186Q195 186 195 182Z";

  function onDown(e) {
    if (e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    down = { x: e.screenX, y: e.screenY, dragging: false };
  }
  function onMove(e) {
    if (!down) return;
    if (!down.dragging) {
      if (Math.hypot(e.screenX - down.x, e.screenY - down.y) < THRESHOLD) return;
      down.dragging = true;
      dragging = true;
      invoke("widget_drag_start", { sx: down.x, sy: down.y });
    }
    invoke("widget_drag_move", { sx: e.screenX, sy: e.screenY });
  }
  async function onUp() {
    if (!down) return;
    const wasDrag = down.dragging;
    down = null;
    if (!wasDrag) return capture();
    await invoke("widget_drag_end");
    dragging = false;
    settle = true; // short squash-settle after snapping (transform only)
  }
  // Rust drives the icon state (click, hotkey, tray and armed mode all report through this event).
  onMount(() => {
    const un = listen("widget-state", (e) => { state = e.payload.state; tip = e.payload.tip; });
    return () => un.then((f) => f());
  });
  const capture = () => invoke("widget_click");
  const menu = (e) => { e.preventDefault(); invoke("widget_menu"); };
</script>

<div
  class="orb"
  class:dragging
  class:settle
  class:busy={state === "busy"}
  class:armed={state === "armed"}
  class:empty={state === "empty"}
  class:error={state === "error"}
  class:done={state === "done"}
  title={tip}
  role="button"
  tabindex="-1"
  aria-label={tip}
  onpointerdown={onDown}
  onpointermove={onMove}
  onpointerup={onUp}
  onpointercancel={onUp}
  oncontextmenu={menu}
  onanimationend={(e) => { if (e.target === e.currentTarget) settle = false; if ((state === "empty" || state === "done") && e.target.classList.contains("mark")) state = "idle"; }}
>
  {#if state === "armed"}<span class="ring"></span>{/if}
  <!-- Lingo mark: two brackets that slide apart while working and snap together when done. -->
  <svg class="mark base" viewBox="30 28 320 328" aria-hidden="true"><g class="a"><path d={BR} /></g><g class="b"><path transform="rotate(180 190 192)" d={BR} /></g></svg>
  <svg class="mark tint" viewBox="30 28 320 328" aria-hidden="true"><g class="a"><path d={BR} /></g><g class="b"><path transform="rotate(180 190 192)" d={BR} /></g></svg>
</div>
