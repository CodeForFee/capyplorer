<!-- On/off switch: clearer than a checkbox for settings. -->
<script lang="ts">
  let { checked = $bindable(false), label, onchange }: { checked?: boolean; label: string; onchange?: (v: boolean) => void } = $props();
</script>

<button
  class="switch"
  class:on={checked}
  role="switch"
  aria-checked={checked}
  aria-label={label}
  onclick={() => {
    checked = !checked;
    onchange?.(checked);
  }}
><i></i></button>

<style>
  .switch {
    all: unset;
    position: relative;
    flex: none;
    width: 40px;
    height: 22px;
    border-radius: 999px;
    background: var(--glass-press);
    box-shadow: inset 0 0 0 1px var(--stroke-strong);
    transition: background var(--t-mid);
  }
  .switch.on {
    background: var(--accent);
    box-shadow: none;
  }
  i {
    position: absolute;
    top: 3px;
    left: 3px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: #fff;
    box-shadow: 0 1px 3px rgb(0 0 0 / 0.3);
    transition: transform var(--t-mid) var(--ease-spring);
  }
  .on i {
    transform: translateX(18px);
  }
  .switch:focus-visible {
    outline: 2px solid rgb(var(--accent-rgb) / 0.8);
    outline-offset: 2px;
  }
</style>
