/* RattleJSON's C interface.
 *
 * Texts are UTF-8 with an explicit length; none that this library returns ends
 * in a zero byte. Every `size_t *len` that receives a length may be NULL.
 *
 * A function that returns a `rattlejson_result *` never returns NULL. Free the
 * result with rattlejson_free(), once. Every text and value that you got from
 * it is valid until then.
 *
 * Results aren't tied to a thread. Several threads may read one at once, but
 * not while another frees it.
 *
 * Where a function takes a value or a result, NULL is allowed and acts as a
 * missing value, so lookups can be chained and checked at the end.
 *
 *     rattlejson_result *r = rattlejson_parse(text, strlen(text), 0);
 *     if (rattlejson_ok(r)) {
 *         int64_t id;
 *         const rattlejson_value *user = rattlejson_get(rattlejson_root(r), "user", 4);
 *         if (rattlejson_int64(rattlejson_get(user, "id", 2), &id)) { ... }
 *     }
 *     rattlejson_free(r);
 */
#ifndef RATTLEJSON_H
#define RATTLEJSON_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct rattlejson_result rattlejson_result;
typedef struct rattlejson_value rattlejson_value;

/* Flags for reading. */
#define RATTLEJSON_STRICT 1u             /* refuse repeated keys (else the last one wins) */
#define RATTLEJSON_UNTRUSTED 2u          /* STRICT, depth 64, 1 MiB strings, 16 MiB input */
#define RATTLEJSON_REPLACE_SURROGATES 4u /* read half a surrogate pair as U+FFFD */
/* Flags for writing. */
#define RATTLEJSON_PRETTY 16u    /* indent by two spaces */
#define RATTLEJSON_SORT_KEYS 32u /* write members in key order */
#define RATTLEJSON_ASCII 64u     /* escape everything outside ASCII */

typedef enum {
    RATTLEJSON_MISSING = 0, /* the value is NULL */
    RATTLEJSON_NULL = 1,
    RATTLEJSON_BOOL = 2,
    RATTLEJSON_NUMBER = 3,
    RATTLEJSON_STRING = 4,
    RATTLEJSON_ARRAY = 5,
    RATTLEJSON_OBJECT = 6
} rattlejson_kind_t;

/* The library's version, such as "0.1.0". */
const char *rattlejson_version(size_t *len);

/* ---- Whole texts ---- */

/* Parses a document. Read it from rattlejson_root(). */
rattlejson_result *rattlejson_parse(const char *json, size_t len, uint32_t flags);
/* Writes a document again. Numbers keep every digit. */
rattlejson_result *rattlejson_format(const char *json, size_t len, uint32_t flags);
/* Writes RFC 8785 canonical JSON, for hashing and signing. */
rattlejson_result *rattlejson_canonicalize(const char *json, size_t len);
/* Repairs broken JSON. rattlejson_fixes() lists the changes. */
rattlejson_result *rattlejson_repair(const char *json, size_t len, uint32_t flags);
/* Applies an RFC 6902 patch, all of it or none. */
rattlejson_result *rattlejson_patch(const char *json, size_t len, const char *patch, size_t patch_len,
                                    uint32_t flags);
/* Writes the RFC 6902 patch that turns `from` into `to`. */
rattlejson_result *rattlejson_diff(const char *from, size_t from_len, const char *to, size_t to_len,
                                   uint32_t flags);

/* For language bindings: a document as a flat list of events, and back. See
 * capi/src/events.rs for the encoding. */
rattlejson_result *rattlejson_to_events(const char *json, size_t len, uint32_t flags);
rattlejson_result *rattlejson_from_events(const uint8_t *data, size_t len, uint32_t flags);

/* ---- Results ---- */

bool rattlejson_ok(const rattlejson_result *result);
/* The text that was written. NULL after an error. */
const char *rattlejson_output(const rattlejson_result *result, size_t *len);
/* Repair's changes, a JSON array of {kind, description, offset, line, column}. */
const char *rattlejson_fixes(const rattlejson_result *result, size_t *len);
/* The error's stable name ("trailing-comma"), message and hint. NULL if none. */
const char *rattlejson_error_code(const rattlejson_result *result, size_t *len);
const char *rattlejson_error_message(const rattlejson_result *result, size_t *len);
const char *rattlejson_error_hint(const rattlejson_result *result, size_t *len);
/* Its place: bytes from 0, and lines and characters from 1. All are 0 if the
 * error has no place, as for a patch that doesn't apply. */
size_t rattlejson_error_offset(const rattlejson_result *result);
size_t rattlejson_error_line(const rattlejson_result *result);
size_t rattlejson_error_column(const rattlejson_result *result);
void rattlejson_free(rattlejson_result *result);

/* ---- Values, which their result owns ---- */

const rattlejson_value *rattlejson_root(const rattlejson_result *result);
/* A rattlejson_kind_t. */
uint32_t rattlejson_kind(const rattlejson_value *value);
bool rattlejson_is_true(const rattlejson_value *value);
/* A string's text, or a number's digits as written. NULL for other kinds. */
const char *rattlejson_text(const rattlejson_value *value, size_t *len);
/* These return false and write nothing if the value isn't a number, or isn't
 * a whole number in range. */
bool rattlejson_int64(const rattlejson_value *value, int64_t *out);
bool rattlejson_uint64(const rattlejson_value *value, uint64_t *out);
/* The nearest double, which may have lost digits. */
bool rattlejson_double(const rattlejson_value *value, double *out);
/* The number of elements or members. */
size_t rattlejson_length(const rattlejson_value *value);
/* The element, or the member's value, at a place. NULL past the end. */
const rattlejson_value *rattlejson_at(const rattlejson_value *value, size_t index);
/* The member's key at a place. NULL past the end. */
const char *rattlejson_key(const rattlejson_value *value, size_t index, size_t *len);
/* The member's value for a key, or what an RFC 6901 pointer names, or NULL. */
const rattlejson_value *rattlejson_get(const rattlejson_value *value, const char *key, size_t len);
const rattlejson_value *rattlejson_pointer(const rattlejson_value *value, const char *pointer, size_t len);

#ifdef __cplusplus
}
#endif

#endif /* RATTLEJSON_H */
