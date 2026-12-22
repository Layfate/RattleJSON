// Compiled by CI, never run: the declarations say what they should.
import { type Fix, JSONError, type JSONValue, format, parse, repair, stringify } from '../index.js';

const value: JSONValue = parse('[1]', { strict: true });
const digits: JSONValue<string> = parse('[1]', { number: (text) => text });
const text: string = stringify({ a: 1n }, { pretty: true });
const fixes: Fix[] = repair(new Uint8Array()).fixes;
const line: number | undefined = new JSONError('').line;
// @ts-expect-error: no such option.
format('', { indent: 4 });
export { digits, fixes, line, text, value };
