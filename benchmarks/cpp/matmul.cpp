// 64x64 integer matrix multiplication on flat arrays
#include <cstdio>
#include <cstdint>

static int64_t a[4096], b[4096], c[4096];

int main() {
    constexpr int64_t n = 64;
    for (int64_t i = 0; i < n * n; ++i) {
        a[i] = i % 7;
        b[i] = i % 5;
    }
    for (int64_t i = 0; i < n; ++i) {
        for (int64_t k = 0; k < n; ++k) {
            for (int64_t j = 0; j < n; ++j) {
                c[i * n + j] += a[i * n + k] * b[k * n + j];
            }
        }
    }
    int64_t checksum = 0;
    for (int64_t i = 0; i < n * n; ++i) checksum += c[i];
    std::printf("%lld\n", static_cast<long long>(checksum));
    return 0;
}
