# The C interface

[`include/rattlejson.h`](include/rattlejson.h) documents every function. Build the shared and static libraries with

```sh
cargo build --release -p rattlejson-c
```

They come out in `target/release` as `librattlejson_c.so` and `librattlejson_c.a` on Linux, `librattlejson_c.dylib` and `librattlejson_c.a` on macOS, and `rattlejson_c.dll`, `rattlejson_c.dll.lib` and `rattlejson_c.lib` on Windows. Link a program with one of them:

```sh
cc -Icapi/include app.c target/release/librattlejson_c.a -lpthread -ldl -lm -o app
```

```c
#include <inttypes.h>
#include <stdio.h>
#include <string.h>
#include "rattlejson.h"

int main(void) {
    const char *json = "{\"user\": {\"id\": 42}}";
    rattlejson_result *r = rattlejson_parse(json, strlen(json), 0);
    if (!rattlejson_ok(r)) {
        size_t len;
        const char *message = rattlejson_error_message(r, &len);
        fprintf(stderr, "%zu:%zu: %.*s\n", rattlejson_error_line(r), rattlejson_error_column(r), (int)len, message);
    } else {
        int64_t id;
        if (rattlejson_int64(rattlejson_pointer(rattlejson_root(r), "/user/id", 8), &id)) {
            printf("%" PRId64 "\n", id);
        }
    }
    rattlejson_free(r);
}
```

One `rattlejson_free` releases a result with every text and value that came from it. A missing value is `NULL`, which every lookup accepts, so a chain needs one check at its end.

This crate holds the project's only `unsafe` code, which turns C's pointers into slices and references. Stock Rust builds it. Rattle doesn't, so none of it is proved: [`tests/test.c`](tests/test.c) calls every function, and CI runs it with AddressSanitizer and UndefinedBehaviorSanitizer.
