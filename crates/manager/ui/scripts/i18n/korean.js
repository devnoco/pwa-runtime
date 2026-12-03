const HANGUL_START = 0xac00;
const HANGUL_END = 0xd7a3;
const LATIN_WITH_FINAL = new Set(["l", "m", "n", "r"]);
const DIGIT_WITH_FINAL = new Set(["0", "1", "3", "6", "7", "8"]);

function endsWithFinalConsonant(word) {
  const last = word.trim().slice(-1);
  const code = last.charCodeAt(0);
  if (code >= HANGUL_START && code <= HANGUL_END) return (code - HANGUL_START) % 28 !== 0;
  if (/\d/.test(last)) return DIGIT_WITH_FINAL.has(last);
  return LATIN_WITH_FINAL.has(last.toLowerCase());
}

// "로" after a vowel or ㄹ (and an "l" sound), "으로" after any other final consonant.
function takesEuro(word) {
  const last = word.trim().slice(-1);
  const code = last.charCodeAt(0);
  if (code >= HANGUL_START && code <= HANGUL_END) {
    const final = (code - HANGUL_START) % 28;
    return final !== 0 && final !== 8;
  }
  return endsWithFinalConsonant(word) && last.toLowerCase() !== "l" && last !== "1" && last !== "7" && last !== "8";
}

export const withDirection = (word) => `${word}${takesEuro(word) ? "으로" : "로"}`;
export const withObject =(word) => `${word}${endsWithFinalConsonant(word) ? "을" : "를"}`;
export const withSubject = (word) => `${word}${endsWithFinalConsonant(word) ? "이" : "가"}`;
