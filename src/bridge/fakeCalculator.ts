/**
 * The calculator row as the core computes it (`launcher/calculator.rs`),
 * for the fake bridge: `+ - * /` (also `×` `÷`), `%` (remainder), `^`
 * (power, right-associative, above a sign), parentheses, signs, decimals
 * and numbers grouped by commas in threes. Needs an operator between two
 * operands; every number, step and result stays within
 * `Number.MAX_SAFE_INTEGER`; rounded half away from zero (as `toFixed` and
 * the core do) to at most 10 places, and to the places 15 digits leave after
 * the whole part of the result or of the largest value an addition,
 * subtraction or remainder worked with (either operand or its result),
 * without trailing zeros.
 *
 * `^` may differ from the core in the last digits: V8's `**` and the
 * core's `powf` (the platform's libm) can round a power differently (say
 * `81.4^7`), so tests here avoid such powers.
 */

const MAX_DECIMALS = 10;
const SIGNIFICANT_DIGITS = 15;
const GROUP_DIGITS = 3;

type Token =
  | { readonly kind: "number"; readonly value: number }
  | { readonly kind: "operator"; readonly symbol: string };

const OPERATORS: Readonly<Record<string, string>> = {
  "+": "+",
  "-": "-",
  "*": "*",
  "×": "*",
  "/": "/",
  "÷": "/",
  "%": "%",
  "^": "^",
  "(": "(",
  ")": ")",
};

/** Digits, or one number as the core reads it: `1,000`, `.5`, `1.25`. */
const NUMBER = /^(?:([1-9]\d{0,2}(?:,\d{3})+)|(\d*))(?:\.(\d+))?/;

function withinRange(value: number): boolean {
  return Number.isFinite(value) && Math.abs(value) <= Number.MAX_SAFE_INTEGER;
}

function tokenize(text: string): Token[] | null {
  const tokens: Token[] = [];
  let rest = text;
  while (rest !== "") {
    const first = rest[0];
    if (/\s/u.test(first)) {
      rest = rest.slice(1);
      continue;
    }
    if (/[\d.]/.test(first)) {
      const match = NUMBER.exec(rest);
      if (match === null) return null;
      const whole = (match[1] ?? match[2] ?? "").replace(/,/g, "");
      const fraction = match[3] ?? "";
      const after = rest.slice(match[0].length);
      // Grouped like the core: groups of three, nothing running on.
      if (whole === "" && fraction === "") return null;
      if (/^[\d.,]/.test(after)) return null;
      const value = Number(`${whole || "0"}.${fraction || "0"}`);
      if (!withinRange(value)) return null;
      tokens.push({ kind: "number", value });
      rest = after;
      continue;
    }
    const symbol = OPERATORS[first];
    if (symbol === undefined) return null;
    tokens.push({ kind: "operator", symbol });
    rest = rest.slice(1);
  }
  return tokens;
}

/** Thrown to stop parsing: the text is not a calculation. */
class NotArithmetic extends Error {}

interface Evaluation {
  readonly value: number;
  /** The largest magnitude an addition, subtraction or remainder worked with. */
  readonly largest: number;
}

function evaluate(text: string): Evaluation | null {
  const tokens = tokenize(text);
  if (tokens === null) return null;
  let position = 0;
  let binaryOperators = 0;
  let largest = 0;
  /** Notes a step that cancels digits: its error shows at its scale. */
  const note = (...steps: number[]): void => {
    largest = Math.max(largest, ...steps.map(Math.abs));
  };
  const peek = (): string | null => {
    const token = tokens[position];
    return token?.kind === "operator" ? token.symbol : null;
  };
  const checked = (value: number): number => {
    if (!withinRange(value)) throw new NotArithmetic();
    return value;
  };
  const sum = (): number => {
    let value = product();
    for (let operator = peek(); operator === "+" || operator === "-";) {
      position += 1;
      binaryOperators += 1;
      const right = product();
      const result = checked(operator === "+" ? value + right : value - right);
      // Multiplying and dividing keep the relative error; cancelling
      // digits shows the operands' error at their scale.
      note(value, right, result);
      value = result;
      operator = peek();
    }
    return value;
  };
  const product = (): number => {
    let value = signed();
    for (
      let operator = peek();
      operator === "*" || operator === "/" || operator === "%";
    ) {
      position += 1;
      binaryOperators += 1;
      const right = signed();
      if (operator !== "*" && right === 0) throw new NotArithmetic();
      const result = checked(
        operator === "*"
          ? value * right
          : operator === "/"
            ? value / right
            : value % right,
      );
      // A remainder cancels the leading digits, like a subtraction.
      if (operator === "%") note(value, right, result);
      value = result;
      operator = peek();
    }
    return value;
  };
  const signed = (): number => {
    const operator = peek();
    if (operator === "-") {
      position += 1;
      return -signed();
    }
    if (operator === "+") {
      position += 1;
      return signed();
    }
    return power();
  };
  const power = (): number => {
    const base = primary();
    if (peek() !== "^") return base;
    position += 1;
    binaryOperators += 1;
    return checked(base ** signed());
  };
  const primary = (): number => {
    const token = tokens[position];
    position += 1;
    if (token?.kind === "number") return token.value;
    if (token?.kind === "operator" && token.symbol === "(") {
      const value = sum();
      if (peek() !== ")") throw new NotArithmetic();
      position += 1;
      return value;
    }
    throw new NotArithmetic();
  };
  try {
    const value = sum();
    return position === tokens.length && binaryOperators > 0
      ? { value, largest }
      : null;
  } catch (error) {
    if (error instanceof NotArithmetic) return null;
    throw error;
  }
}

/**
 * Rounded to the places 15 digits leave after the whole part of the larger
 * of the result and `largest` (at most 10), without trailing zeros or `-0`.
 */
function plain({ value, largest }: Evaluation): string {
  const wholeDigits = String(
    Math.trunc(Math.max(largest, Math.abs(value))),
  ).length;
  const decimals = Math.min(
    MAX_DECIMALS,
    Math.max(0, SIGNIFICANT_DIGITS - wholeDigits),
  );
  const fixed = value.toFixed(decimals);
  const trimmed = fixed.includes(".")
    ? fixed.replace(/0+$/, "").replace(/\.$/, "")
    : fixed;
  return trimmed === "-0" ? "0" : trimmed;
}

/** Commas between groups of three digits of the whole part. */
function grouped(plainResult: string): string {
  const [whole, fraction] = plainResult.split(".");
  const sign = whole.startsWith("-") ? "-" : "";
  const digits = whole.slice(sign.length);
  const withCommas = digits.replace(
    new RegExp(`\\B(?=(\\d{${GROUP_DIGITS}})+$)`, "g"),
    ",",
  );
  return `${sign}${withCommas}${fraction === undefined ? "" : `.${fraction}`}`;
}

export interface FakeCalculation {
  /** The result with thousands separators: the row's title. */
  readonly title: string;
  /** The plain result: what is copied, and the key. */
  readonly result: string;
}

/** The calculator row's result for `raw`, or null when it offers none. */
export function fakeCalculate(raw: string): FakeCalculation | null {
  const evaluation = evaluate(raw.trim());
  if (evaluation === null) return null;
  const result = plain(evaluation);
  return { title: grouped(result), result };
}
