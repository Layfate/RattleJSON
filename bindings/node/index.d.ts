/** JSON text, as a string or as UTF-8. */
export type Text = string | Uint8Array;

export type JSONValue<N = number | bigint> =
  | null
  | boolean
  | N
  | string
  | JSONValue<N>[]
  | { [key: string]: JSONValue<N> };

export interface ReadOptions {
  /** Refuse repeated keys. Otherwise the last one wins. */
  strict?: boolean;
  /** `strict`, with limits: depth 64, strings of 1 MiB and 16 MiB of input. */
  untrusted?: boolean;
}

export interface WriteOptions {
  /** Indent by two spaces. */
  pretty?: boolean;
  /** Write members in key order. */
  sortKeys?: boolean;
  /** Escape everything outside ASCII. */
  ascii?: boolean;
}

export interface ParseOptions<N> extends ReadOptions {
  /** Read half a surrogate pair, such as `"\ud800"`, as U+FFFD instead of refusing it. */
  replaceSurrogates?: boolean;
  /** Makes a value from a number's digits, as they stand in the text. */
  number?: (digits: string) => N;
}

/** What is wrong with a text, and where. */
export class JSONError extends SyntaxError {
  /** A stable name, such as `trailing-comma`. */
  readonly code: string;
  readonly hint?: string;
  /**
   * The place: bytes of UTF-8 from 0, and lines and characters from 1. All
   * three are missing if the error has no place, as for a patch that doesn't apply.
   */
  readonly offset?: number;
  readonly line?: number;
  readonly column?: number;
}

export interface Fix {
  kind: string;
  description: string;
  offset: number;
  line: number;
  column: number;
}

/** The version of the library that does the parsing. */
export function version(): string;

/** Parses a JSON text. A whole number that a double can't hold exactly becomes a BigInt. */
export function parse(text: Text, options?: ParseOptions<number | bigint>): JSONValue;
export function parse<N>(text: Text, options: ParseOptions<N> & { number: (digits: string) => N }): JSONValue<N>;

/**
 * Writes null, booleans, finite numbers, BigInts, strings, arrays and plain
 * objects. Anything else throws a TypeError, `undefined` too: nothing is
 * dropped or turned into null.
 */
export function stringify(value: unknown, options?: WriteOptions): string;

/** Writes a JSON text again, indented unless `pretty` is false. Numbers keep every digit. */
export function format(text: Text, options?: ReadOptions & WriteOptions): string;

/** Writes a JSON text as RFC 8785's canonical JSON, for hashing and signing. */
export function canonicalize(text: Text): string;

/** Turns broken JSON into valid JSON, and lists each change. */
export function repair(text: Text, options?: Pick<ReadOptions, 'untrusted'>): { text: string; fixes: Fix[] };

/** Applies an RFC 6902 JSON Patch, all of it or none. Both are JSON texts, and so is the result. */
export function patch(text: Text, changes: Text, options?: WriteOptions): string;

/** Writes the RFC 6902 JSON Patch that turns one JSON text into another. */
export function diff(before: Text, after: Text, options?: WriteOptions): string;
