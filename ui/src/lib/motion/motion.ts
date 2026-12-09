// Motion helpers. Everything animates transform/opacity only, and respects reduced motion.

import { cubicOut } from "svelte/easing";
import type { TransitionConfig } from "svelte/transition";

export function reducedMotion(): boolean {
  return (
    document.documentElement.dataset.motion === "reduced" ||
    matchMedia("(prefers-reduced-motion: reduce)").matches
  );
}

/**
 * Run a DOM update inside a View Transition. "forward"/"back" slide in the
 * direction of travel (folders), "fade" crossfades (view or theme switch).
 */
export function viewTransition(direction: "forward" | "back" | "fade" | "none", update: () => void | Promise<void>) {
  const doc = document as Document & { startViewTransition?: (cb: () => void | Promise<void>) => { finished: Promise<void> } };
  if (direction === "none" || !doc.startViewTransition || reducedMotion()) {
    void update();
    return;
  }
  if (direction !== "fade") document.documentElement.dataset.nav = direction;
  const t = doc.startViewTransition(update);
  t.finished.finally(() => delete document.documentElement.dataset.nav);
}

/** Damped-spring easing (approximation of stiffness 260, damping 20). */
export function spring(t: number): number {
  const w = 12;
  const z = 0.62;
  return 1 - Math.exp(-z * w * t) * Math.cos(w * Math.sqrt(1 - z * z) * t);
}

/** Popovers and menus: scale from the anchor with a springy settle. */
export function pop(node: Element, { duration = 260, origin = "top left" }: { duration?: number; origin?: string } = {}): TransitionConfig {
  if (reducedMotion()) return { duration: 0 };
  (node as HTMLElement).style.transformOrigin = origin;
  return {
    duration,
    css: (t) => {
      const s = spring(t);
      return `opacity:${Math.min(1, t * 2.2)};transform:scale(${0.92 + 0.08 * s}) translateY(${(1 - s) * -4}px)`;
    },
  };
}

/** Sheets and dialogs: rise + fade. */
export function rise(node: Element, { duration = 320, y = 14 }: { duration?: number; y?: number } = {}): TransitionConfig {
  if (reducedMotion()) return { duration: 0 };
  return {
    duration,
    css: (t) => {
      const s = spring(t);
      return `opacity:${cubicOut(t)};transform:translateY(${(1 - s) * y}px) scale(${0.985 + 0.015 * s})`;
    },
  };
}

/** Overlays that grow out of the middle (Quick Look). */
export function zoom(node: Element, { duration = 340 }: { duration?: number } = {}): TransitionConfig {
  if (reducedMotion()) return { duration: 0 };
  return {
    duration,
    css: (t) => {
      const s = spring(t);
      return `opacity:${Math.min(1, t * 2)};transform:scale(${0.9 + 0.1 * s})`;
    },
  };
}

/** Side panels slide in from the right edge. */
export function slideRight(node: Element, { duration = 300, x = 28 }: { duration?: number; x?: number } = {}): TransitionConfig {
  if (reducedMotion()) return { duration: 0 };
  return {
    duration,
    css: (t) => {
      const s = spring(t);
      return `opacity:${cubicOut(t)};transform:translateX(${(1 - s) * x}px)`;
    },
  };
}

export function fade(node: Element, { duration = 160 }: { duration?: number } = {}): TransitionConfig {
  if (reducedMotion()) return { duration: 0 };
  return { duration, css: (t) => `opacity:${cubicOut(t)}` };
}

