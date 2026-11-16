<script>
  import { invoke } from "@tauri-apps/api/core";
  let a = $state(null); // { x0, y0, x1, y1 } in CSS px
  const rect = $derived(a && { x: Math.min(a.x0, a.x1), y: Math.min(a.y0, a.y1), w: Math.abs(a.x1 - a.x0), h: Math.abs(a.y1 - a.y0) });
  const down = (e) => { e.currentTarget.setPointerCapture(e.pointerId); a = { x0: e.clientX, y0: e.clientY, x1: e.clientX, y1: e.clientY }; };
  const move = (e) => { if (a) { a.x1 = e.clientX; a.y1 = e.clientY; } };
  const up = () => { const r = rect; a = null; r && r.w >= 8 && r.h >= 8 ? invoke("capture_finish", r) : invoke("capture_cancel"); };
  const key = (e) => { if (e.key === "Escape") invoke("capture_cancel"); };
</script>

<svelte:window onkeydown={key} />
<div class="cap" role="presentation" onpointerdown={down} onpointermove={move} onpointerup={up}>
  {#if rect}<div class="sel" style="left:{rect.x}px;top:{rect.y}px;width:{rect.w}px;height:{rect.h}px"></div>{:else}<div class="hint">Drag over the text to capture it · Esc to cancel</div>{/if}
</div>
