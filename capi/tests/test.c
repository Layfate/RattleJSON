/* Exercises every function of the C interface. See capi/README.md to run it. */
#include "rattlejson.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int failures = 0;

#define CHECK(condition)                                                   \
    do {                                                                   \
        if (!(condition)) {                                                \
            fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
            failures++;                                                    \
        }                                                                  \
    } while (0)

static bool is(const char *text, size_t len, const char *expected) {
    return text != NULL && len == strlen(expected) && memcmp(text, expected, len) == 0;
}

/* Whether a call wrote just `expected`. Frees its result. */
static bool gives(rattlejson_result *result, const char *expected) {
    size_t len;
    const char *text = rattlejson_output(result, &len);
    bool same = rattlejson_ok(result) && is(text, len, expected);
    if (!same) fprintf(stderr, "gave %.*s\n", (int)len, text ? text : "");
    rattlejson_free(result);
    return same;
}

#define TEXT(s) (s), strlen(s)

static void values(void) {
    const char *json = "{\"id\": 12345678901234567890, \"neg\": -7, \"pi\": 3.25, \"tags\": [\"a\", \"\\u00e9\"],"
                       " \"on\": true, \"off\": false, \"none\": null}";
    rattlejson_result *r = rattlejson_parse(TEXT(json), 0);
    CHECK(rattlejson_ok(r));
    CHECK(rattlejson_error_code(r, NULL) == NULL);
    const rattlejson_value *root = rattlejson_root(r);
    CHECK(rattlejson_kind(root) == RATTLEJSON_OBJECT);
    CHECK(rattlejson_length(root) == 7);

    size_t len;
    int64_t i = 1;
    uint64_t u = 0;
    double d = 0;
    const rattlejson_value *id = rattlejson_get(root, TEXT("id"));
    CHECK(rattlejson_kind(id) == RATTLEJSON_NUMBER);
    CHECK(!rattlejson_int64(id, &i) && i == 1);
    CHECK(rattlejson_uint64(id, &u) && u == 12345678901234567890u);
    const char *text = rattlejson_text(id, &len);
    CHECK(is(text, len, "12345678901234567890"));
    CHECK(rattlejson_int64(rattlejson_get(root, TEXT("neg")), &i) && i == -7);
    CHECK(rattlejson_double(rattlejson_get(root, TEXT("pi")), &d) && d == 3.25);
    CHECK(rattlejson_is_true(rattlejson_get(root, TEXT("on"))));
    CHECK(!rattlejson_is_true(rattlejson_get(root, TEXT("off"))));
    CHECK(rattlejson_kind(rattlejson_get(root, TEXT("off"))) == RATTLEJSON_BOOL);
    CHECK(rattlejson_kind(rattlejson_get(root, TEXT("none"))) == RATTLEJSON_NULL);

    const rattlejson_value *tags = rattlejson_get(root, TEXT("tags"));
    CHECK(rattlejson_kind(tags) == RATTLEJSON_ARRAY && rattlejson_length(tags) == 2);
    text = rattlejson_text(rattlejson_at(tags, 1), &len);
    CHECK(is(text, len, "\xC3\xA9"));
    CHECK(rattlejson_at(tags, 2) == NULL);
    CHECK(rattlejson_pointer(root, TEXT("/tags/0")) == rattlejson_at(tags, 0));
    CHECK(rattlejson_pointer(root, TEXT("tags")) == NULL);
    CHECK(rattlejson_at(root, 3) == tags);
    text = rattlejson_key(root, 3, &len);
    CHECK(is(text, len, "tags"));
    CHECK(rattlejson_key(root, 7, &len) == NULL && len == 0);

    /* A missing value goes through every lookup. */
    const rattlejson_value *missing = rattlejson_get(rattlejson_get(root, TEXT("x")), TEXT("y"));
    CHECK(missing == NULL && rattlejson_kind(missing) == RATTLEJSON_MISSING);
    CHECK(rattlejson_length(missing) == 0 && rattlejson_text(missing, NULL) == NULL);
    CHECK(!rattlejson_int64(missing, &i) && !rattlejson_is_true(missing));
    rattlejson_free(r);
}

static void errors(void) {
    size_t len;
    rattlejson_result *r = rattlejson_parse(TEXT("{\n  \"a\": [1,]\n}"), 0);
    CHECK(!rattlejson_ok(r));
    const char *text = rattlejson_error_code(r, &len);
    CHECK(is(text, len, "trailing-comma"));
    CHECK(rattlejson_error_message(r, &len) != NULL && len > 0);
    CHECK(rattlejson_error_hint(r, &len) != NULL && len > 0);
    CHECK(rattlejson_error_line(r) == 2 && rattlejson_error_column(r) == 10 && rattlejson_error_offset(r) == 11);
    CHECK(rattlejson_root(r) == NULL && rattlejson_output(r, NULL) == NULL);
    rattlejson_free(r);

    r = rattlejson_parse(NULL, 0, 0);
    text = rattlejson_error_code(r, &len);
    CHECK(is(text, len, "empty-input"));
    rattlejson_free(r);
    rattlejson_free(NULL);
    CHECK(!rattlejson_ok(NULL));

    /* Too deep is an error, not a crash. */
    char *deep = malloc(1000000);
    memset(deep, '[', 1000000);
    r = rattlejson_parse(deep, 1000000, RATTLEJSON_UNTRUSTED);
    text = rattlejson_error_code(r, &len);
    CHECK(is(text, len, "depth-limit"));
    rattlejson_free(r);
    free(deep);
}

static void texts(void) {
    CHECK(gives(rattlejson_format(TEXT("{ \"b\": 1.50, \"a\": \"\xC3\xA9\" }"), RATTLEJSON_SORT_KEYS | RATTLEJSON_ASCII),
                "{\"a\":\"\\u00e9\",\"b\":1.50}"));
    CHECK(gives(rattlejson_format(TEXT("[1]"), RATTLEJSON_PRETTY), "[\n  1\n]"));
    CHECK(gives(rattlejson_format(TEXT("[\"\\ud800\"]"), RATTLEJSON_REPLACE_SURROGATES), "[\"\xEF\xBF\xBD\"]"));
    CHECK(gives(rattlejson_canonicalize(TEXT("{\"b\": 1.50, \"a\": 1e2}")), "{\"a\":100,\"b\":1.5}"));
    CHECK(gives(rattlejson_patch(TEXT("{\"a\":1}"), TEXT("[{\"op\":\"add\",\"path\":\"/b\",\"value\":2}]"), 0),
                "{\"a\":1,\"b\":2}"));
    CHECK(gives(rattlejson_diff(TEXT("{\"a\":1}"), TEXT("{\"a\":2}"), 0),
                "[{\"op\":\"replace\",\"path\":\"/a\",\"value\":2}]"));

    size_t len;
    rattlejson_result *r = rattlejson_repair(TEXT("{a: 1,}"), 0);
    const char *text = rattlejson_output(r, &len);
    CHECK(is(text, len, "{\"a\": 1}"));
    rattlejson_result *fixes = rattlejson_parse(rattlejson_fixes(r, NULL), (rattlejson_fixes(r, &len), len), 0);
    CHECK(rattlejson_length(rattlejson_root(fixes)) == 2);
    rattlejson_free(fixes);
    rattlejson_free(r);

    r = rattlejson_parse(TEXT("{\"a\":1,\"a\":2}"), RATTLEJSON_STRICT);
    text = rattlejson_error_code(r, &len);
    CHECK(is(text, len, "duplicate-key"));
    rattlejson_free(r);

    r = rattlejson_to_events(TEXT("[1,{\"k\":\"v\"}]"), 0);
    text = rattlejson_output(r, &len);
    CHECK(len == 1 + 6 + 1 + 6 + 6 + 1 + 1);
    CHECK(gives(rattlejson_from_events((const uint8_t *)text, len, 0), "[1,{\"k\":\"v\"}]"));
    rattlejson_free(r);
}

int main(void) {
    size_t len;
    const char *version = rattlejson_version(&len);
    printf("RattleJSON %.*s\n", (int)len, version);
    values();
    errors();
    texts();
    if (failures == 0) puts("ok");
    return failures != 0;
}
