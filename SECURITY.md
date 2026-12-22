# Security

## Reporting a problem

Please report vulnerabilities privately, through GitHub's
[security advisories](https://github.com/Layfate/RattleJSON/security/advisories/new),
not in a public issue. Say what you found, how to reproduce it, and what it
affects. Expect an answer within a week.

RattleJSON is experimental, for a research-preview language, and has not had
an independent security review.

## What counts

A parser is a security boundary, so these are all security bugs:

- a crash, hang, or abort on any input, with any options;
- memory or time out of proportion to the input under `Limits::untrusted()`;
- accepting input that isn't JSON, or refusing JSON, under the default options;
- the streaming and in-memory parsers disagreeing about the same input;
- repair returning invalid JSON, or changing valid JSON;
- a JSON Patch that fails yet changes the document;
- memory errors in the C interface, or in the Python and Node.js packages, when
  the caller keeps to what `rattlejson.h` asks.

## Parsing untrusted input

- Use `Options::untrusted()`: it refuses repeated keys (a common source of
  disagreement between parsers that check and parsers that use a value) and
  caps depth at 64, strings at 1 MiB, numbers at 100 characters and input at
  16 MiB.
- The default limits stop stack and memory exhaustion from nesting, but allow
  large input. Set `max_input_bytes` for anything that comes over a network.
- Repair guesses what malformed text meant. Never repair input to make it
  pass a check that it should fail.
- Numbers are kept as text, so a 4,096-digit number costs 4 KiB, not a
  slow conversion; conversions happen only when you call them.
