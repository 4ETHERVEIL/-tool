/*
 * Xenora Tool - Lua 5.3 compiler shim
 *
 * Wraps the stock Lua 5.3.6 front end (luaL_loadbufferx + lua_dump) so the
 * Rust engine can turn UTF-8 Lua source text into standard Lua 5.3 bytecode
 * without spawning a second process or depending on a JVM.
 */
#include <stddef.h>
#include <stdlib.h>
#include <string.h>

#include "lauxlib.h"
#include "lua.h"

typedef struct {
    unsigned char *data;
    size_t len;
    size_t cap;
} XenoraBuffer;

static char *xenora_strdup(const char *text) {
    size_t len;
    char *copy;
    if (text == NULL) {
        text = "unknown Lua error";
    }
    len = strlen(text);
    copy = (char *)malloc(len + 1);
    if (copy != NULL) {
        memcpy(copy, text, len + 1);
    }
    return copy;
}

static int xenora_writer(lua_State *L, const void *block, size_t size, void *userdata) {
    XenoraBuffer *buffer = (XenoraBuffer *)userdata;
    size_t needed;
    size_t cap;
    unsigned char *next;
    (void)L;

    if (size == 0) {
        return 0;
    }
    needed = buffer->len + size;
    if (needed < buffer->len) {
        return 1;
    }
    if (needed > buffer->cap) {
        cap = buffer->cap == 0 ? 4096 : buffer->cap;
        while (cap < needed) {
            if (cap > ((size_t)-1) / 2) {
                cap = needed;
                break;
            }
            cap *= 2;
        }
        next = (unsigned char *)realloc(buffer->data, cap);
        if (next == NULL) {
            return 1;
        }
        buffer->data = next;
        buffer->cap = cap;
    }
    memcpy(buffer->data + buffer->len, block, size);
    buffer->len = needed;
    return 0;
}

/*
 * Compile Lua source text to standard Lua 5.3 bytecode.
 *
 * Returns 0 on success and stores a malloc'ed buffer in *out_data / *out_len.
 * Returns non-zero on failure and stores a malloc'ed message in *err_msg.
 * Both outputs must be released with xenora_lua_free().
 */
int xenora_lua_compile(const char *source,
                       size_t source_len,
                       const char *chunk_name,
                       int strip,
                       unsigned char **out_data,
                       size_t *out_len,
                       char **err_msg) {
    lua_State *L;
    XenoraBuffer buffer;
    int status;

    if (out_data == NULL || out_len == NULL || err_msg == NULL) {
        return 1;
    }
    *out_data = NULL;
    *out_len = 0;
    *err_msg = NULL;

    if (source == NULL && source_len != 0) {
        *err_msg = xenora_strdup("source buffer is missing");
        return 1;
    }

    L = luaL_newstate();
    if (L == NULL) {
        *err_msg = xenora_strdup("cannot create a Lua state");
        return 1;
    }

    status = luaL_loadbufferx(L, source == NULL ? "" : source, source_len,
                              chunk_name == NULL ? "=(xenora)" : chunk_name, "t");
    if (status != LUA_OK) {
        const char *message = lua_tostring(L, -1);
        *err_msg = xenora_strdup(message == NULL ? "Lua syntax error" : message);
        lua_close(L);
        return 1;
    }

    buffer.data = NULL;
    buffer.len = 0;
    buffer.cap = 0;
    status = lua_dump(L, xenora_writer, &buffer, strip != 0);
    lua_close(L);
    if (status != 0) {
        free(buffer.data);
        *err_msg = xenora_strdup("Lua bytecode dump failed");
        return 1;
    }

    *out_data = buffer.data;
    *out_len = buffer.len;
    return 0;
}

void xenora_lua_free(void *pointer) {
    free(pointer);
}

const char *xenora_lua_version(void) {
    return LUA_RELEASE;
}
