#include <windows.h>

int _fltused = 1;

extern int main(void);

__declspec(dllexport) void print_i64(long long val) {
    char buf[32];
    int len = 0;
    long long tmp = val;
    if (tmp < 0) {
        buf[len++] = '-';
        tmp = -tmp;
    }
    char digits[20];
    int i = 0;
    if (tmp == 0) {
        digits[i++] = '0';
    } else {
        while (tmp > 0) {
            digits[i++] = (char)(tmp % 10) + '0';
            tmp /= 10;
        }
    }
    while (i > 0) {
        buf[len++] = digits[--i];
    }
    buf[len++] = '\n';

    HANDLE handle = GetStdHandle(STD_OUTPUT_HANDLE);
    if (handle == INVALID_HANDLE_VALUE || handle == NULL) return;
    DWORD written;
    WriteFile(handle, buf, len, &written, NULL);
}

__declspec(dllexport) void print_f64(double val) {
    char buf[64];
    int len = 0;
    if (val < 0) {
        buf[len++] = '-';
        val = -val;
    }
    long long whole = (long long)val;
    double frac = val - (double)whole;
    char digits[20];
    int i = 0;
    if (whole == 0) {
        digits[i++] = '0';
    } else {
        long long tmp = whole;
        while (tmp > 0) {
            digits[i++] = (char)(tmp % 10) + '0';
            tmp /= 10;
        }
    }
    while (i > 0) {
        buf[len++] = digits[--i];
    }
    if (frac > 0.000001) {
        buf[len++] = '.';
        for (int d = 0; d < 6 && frac > 0.000001; d++) {
            frac *= 10.0;
            int digit = (int)frac;
            buf[len++] = (char)digit + '0';
            frac -= (double)digit;
        }
    }
    buf[len++] = '\n';
    HANDLE handle = GetStdHandle(STD_OUTPUT_HANDLE);
    if (handle == INVALID_HANDLE_VALUE || handle == NULL) return;
    DWORD written;
    WriteFile(handle, buf, len, &written, NULL);
}

__declspec(dllexport) void print_str(long long ptr) {
    if (ptr == 0) return;
    const char *s = (const char *)(size_t)ptr;
    int len = 0;
    while (s[len]) len++;
    if (len == 0) return;

    HANDLE handle = GetStdHandle(STD_OUTPUT_HANDLE);
    if (handle == INVALID_HANDLE_VALUE || handle == NULL) return;
    DWORD written;
    WriteFile(handle, s, len, &written, NULL);
    WriteFile(handle, "\n", 1, &written, NULL);
}

/* Reads one line (without the trailing newline) into buf.
 * Returns the number of bytes read, or -1 on end of input. */
__declspec(dllexport) long long bpc_read_line(long long buf_ptr, long long buf_size) {
    if (buf_ptr == 0 || buf_size <= 0) return -1;
    char *buf = (char *)(size_t)buf_ptr;
    DWORD cap = (DWORD)buf_size;
    HANDLE in = GetStdHandle(STD_INPUT_HANDLE);
    if (in == INVALID_HANDLE_VALUE || in == NULL) return -1;

    DWORD len = 0;
    int saw_any = 0;
    while (len + 1 < cap) {
        char ch;
        DWORD got = 0;
        if (!ReadFile(in, &ch, 1, &got, NULL) || got == 0) {
            if (!saw_any) return -1;
            break;
        }
        saw_any = 1;
        if (ch == '\n') break;
        if (ch != '\r') buf[len++] = ch;
    }
    buf[len] = 0;
    return (long long)len;
}

__declspec(dllexport) long long bpc_str_equal(long long a_ptr, long long b_ptr) {
    if (a_ptr == 0 || b_ptr == 0) return (a_ptr == b_ptr) ? 1 : 0;
    const char *a = (const char *)(size_t)a_ptr;
    const char *b = (const char *)(size_t)b_ptr;
    while (*a && *b) {
        if (*a != *b) return 0;
        a++;
        b++;
    }
    return (*a == 0 && *b == 0) ? 1 : 0;
}

__declspec(dllexport) long long read_i64(void) {
    char buf[32];
    DWORD got = 0;
    HANDLE in = GetStdHandle(STD_INPUT_HANDLE);
    if (in == INVALID_HANDLE_VALUE || in == NULL) return 0;

    DWORD len = 0;
    while (len + 1 < (DWORD)sizeof(buf)) {
        char ch;
        DWORD n = 0;
        if (!ReadFile(in, &ch, 1, &n, NULL) || n == 0) break;
        if (ch == '\n') break;
        if (ch != '\r') buf[len++] = ch;
    }
    buf[len] = 0;

    DWORD i = 0;
    while (buf[i] == ' ' || buf[i] == '\t') i++;
    int negative = 0;
    if (buf[i] == '-' || buf[i] == '+') {
        negative = (buf[i] == '-');
        i++;
    }
    long long value = 0;
    while (buf[i] >= '0' && buf[i] <= '9') {
        value = value * 10 + (buf[i] - '0');
        i++;
    }
    return negative ? -value : value;
}

__declspec(dllexport) void bplus_exit(long long code) {
    ExitProcess((UINT)code);
}

/* Array bounds check. Returns for a valid index, otherwise reports a panic
 * and terminates the process with a dedicated exit code. */
__declspec(dllexport) void bpc_bounds_check(long long index, long long len) {
    if (index >= 0 && index < len) return;
    print_str((long long)(size_t)"panic: index out of bounds");
    ExitProcess(134);
}

static int launched_by_bpc(void) {
    char buf[2];
    DWORD n = GetEnvironmentVariableA("BPC_RUN", buf, 2);
    return n > 0;
}

static void bplus_pause(void) {
    HANDLE in = GetStdHandle(STD_INPUT_HANDLE);
    if (in == INVALID_HANDLE_VALUE || in == NULL) return;
    DWORD mode;
    if (!GetConsoleMode(in, &mode)) return;

    HANDLE out = GetStdHandle(STD_OUTPUT_HANDLE);
    DWORD written;
    const char msg[] = "\nPress any key to continue...\n";
    if (out != INVALID_HANDLE_VALUE && out != NULL) {
        WriteFile(out, msg, (DWORD)(sizeof(msg) - 1), &written, NULL);
    }
    char ch;
    DWORD read;
    ReadFile(in, &ch, 1, &read, NULL);
}

__declspec(dllexport) void bplus_start(void) {
    int code = (int)main();
    if (!launched_by_bpc()) {
        bplus_pause();
    }
    ExitProcess((UINT)code);
}
