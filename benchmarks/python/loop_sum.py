n = 20_000_000
total = 0
for i in range(1, n + 1):
    total += (i * i) % 97
print(total)
