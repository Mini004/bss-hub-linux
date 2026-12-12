/* aurex-qurl.so (built by aurex-setup into /var/lib/bss/aurex, copied to ~/.local/lib/bss; LD_PRELOAD in Aurex's Flatpak).
 * Aurex 0.5.2 opens Roblox with QUrl("roblox://placeId=...", QUrl::StrictMode) (src/platform/linux.cpp
 * open_client). Qt reads "placeId=..." as the host and refuses the '=': isValid() is false, so on
 * Linux Aurex never launched or moved Roblox, only share links passed ("Roblox could not be launched
 * after retrying; check its installation", 12-11). In that QUrl constructor this hands Qt
 * "roblox:X" for "roblox://X" (X is then the path, which Qt accepts); aurex-openuri turns it back. */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdint.h>
#include <string.h>

typedef struct { void *d; const uint16_t *ptr; intptr_t size; } QStringRaw; /* Qt 6's QString */
typedef void (*Ctor)(void *self, const QStringRaw *url, int mode);
/* QString::fromUtf8(QByteArrayView): QString returned through a hidden pointer, the view as (size, data) */
typedef void (*FromUtf8)(QStringRaw *ret, intptr_t size, const char *data);

/* 1 with out = "roblox:X" when s is the ASCII string "roblox://X", else 0 */
static int roblox(const QStringRaw *s, char *out, intptr_t cap) {
    static const char prefix[] = "roblox://";
    intptr_t i;
    if (!s->ptr || s->size <= 9 || s->size - 2 >= cap)
        return 0;
    for (i = 0; i < 9; i++)
        if (s->ptr[i] != (uint16_t)prefix[i])
            return 0;
    memcpy(out, "roblox:", 7);
    for (i = 9; i < s->size; i++) {
        if (s->ptr[i] >= 128)
            return 0;
        out[i - 2] = (char)s->ptr[i];
    }
    return 1;
}

static void construct(const char *symbol, void *self, const QStringRaw *url, int mode) {
    Ctor real = (Ctor)dlsym(RTLD_NEXT, symbol);
    FromUtf8 from_utf8 = (FromUtf8)dlsym(RTLD_NEXT, "_ZN7QString8fromUtf8E14QByteArrayView");
    char buf[512];
    if (from_utf8 && roblox(url, buf, sizeof buf)) {
        QStringRaw tmp;
        from_utf8(&tmp, url->size - 2, buf);
        real(self, &tmp, mode); /* shortcut: tmp is never freed, ~100 bytes per Roblox launch */
        return;
    }
    real(self, url, mode);
}

void _ZN4QUrlC1ERK7QStringNS_11ParsingModeE(void *self, const QStringRaw *url, int mode) {
    construct("_ZN4QUrlC1ERK7QStringNS_11ParsingModeE", self, url, mode);
}
void _ZN4QUrlC2ERK7QStringNS_11ParsingModeE(void *self, const QStringRaw *url, int mode) {
    construct("_ZN4QUrlC2ERK7QStringNS_11ParsingModeE", self, url, mode);
}
