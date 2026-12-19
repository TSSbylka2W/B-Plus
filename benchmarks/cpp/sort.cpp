// Insertion sort of 4000 pseudo-random values
#include <cstdio>
#include <cstdint>

static int64_t xs[4000];

int main() {
    constexpr int64_t n = 4000;
    int64_t seed = 12345;
    for (int64_t i = 0; i < n; ++i) {
        seed = (seed * 1103515245 + 12345) % 2147483648LL;
        xs[i] = seed % 100000;
    }
    for (int64_t i = 1; i < n; ++i) {
        int64_t value = xs[i];
        int64_t j = i - 1;
        while (j >= 0 && xs[j] > value) {
            xs[j + 1] = xs[j];
            --j;
        }
        xs[j + 1] = value;
    }
    int64_t checksum = 0;
    for (int64_t i = 0; i < n; ++i) checksum = (checksum * 31 + xs[i]) % 1000000007LL;
    std::printf("%lld\n", static_cast<long long>(checksum));
    return 0;
}
