import { uid, type Deck, type Slide } from "../../lib/office-types";
import { cloneObjects } from "./selection";

export function duplicateSlideAt(deck: Deck, index: number): Deck {
  const target = deck.slides[index];
  if (!target) return deck;
  const { objects, idMap } = cloneObjects(target.objects);
  const copy: Slide = JSON.parse(JSON.stringify(target));
  copy.id = uid();
  copy.objects = objects;
  copy.animations = (target.animations ?? []).map((a) => ({
    ...a,
    id: uid(),
    objectId: idMap.get(a.objectId) ?? a.objectId,
  }));
  return {
    ...deck,
    slides: [...deck.slides.slice(0, index + 1), copy, ...deck.slides.slice(index + 1)],
  };
}

export function deleteSlideAt(deck: Deck, index: number): Deck {
  if (deck.slides.length <= 1) return deck;
  return { ...deck, slides: deck.slides.filter((_, i) => i !== index) };
}

export function toggleSlideHiddenAt(deck: Deck, index: number): Deck {
  return {
    ...deck,
    slides: deck.slides.map((s, i) => (i === index ? { ...s, hidden: !s.hidden } : s)),
  };
}
