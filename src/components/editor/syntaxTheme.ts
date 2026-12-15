import { HighlightStyle, syntaxHighlighting } from '@codemirror/language';
import { tags as t } from '@lezer/highlight';
import { luaTags } from './luaLanguage';

function createHighlight(light: boolean) {
  const color = (dark: string, day: string) => light ? day : dark;
  return HighlightStyle.define([
    { tag: [t.name, t.variableName], color: color('#9cdcfe', '#16467b') },
    { tag: [t.propertyName, t.attributeName], color: color('#93d7cf', '#006861') },
    { tag: [t.namespace, t.typeName, t.className, t.tagName], color: color('#4ec9b0', '#00685b') },
    { tag: [t.keyword, t.modifier, t.self, t.bool, t.null, t.atom], color: color('#69b5ff', '#0046ae') },
    { tag: [t.controlKeyword, t.operatorKeyword, t.moduleKeyword], color: color('#d89ada', '#882388') },
    { tag: [t.operator, t.punctuation], color: color('#d4d4d4', '#494440') },
    { tag: [t.constant(t.name), t.labelName, t.macroName, t.annotation], color: color('#73c8ff', '#175b9b') },
    { tag: [t.function(t.variableName), t.function(t.propertyName), t.function(t.definition(t.variableName))],
      color: color('#dcdcaa', '#795300') },
    { tag: luaTags.parameter, color: color('#f0b790', '#90400b') },
    { tag: luaTags.global, color: color('#b7b3ff', '#574095') },
    { tag: [t.number, t.color, t.unit, t.changed], color: color('#b5cea8', '#13633c') },
    { tag: [t.string, t.character, t.url, t.link], color: color('#ce9178', '#a02d20') },
    { tag: [t.escape, t.regexp, t.special(t.string), t.deleted], color: color('#ff998b', '#ae153a') },
    { tag: [t.meta, t.comment], color: color('#80ab70', '#486939'), fontStyle: 'italic' },
    { tag: luaTags.bracketOne, color: color('#ffd700', '#835600') },
    { tag: luaTags.bracketTwo, color: color('#da90ef', '#842ba1') },
    { tag: luaTags.bracketThree, color: color('#67bfff', '#005b98') },
  ]);
}

const styles = { dark: createHighlight(false), light: createHighlight(true) };

export function syntaxExtForTheme(theme: keyof typeof styles) {
  return syntaxHighlighting(styles[theme]);
}
