# Тесты

## Unit-тесты компилятора

```bash
cd zig
zig build test
```

## E2E-тесты примеров

Собирают `examples/*.b+` настоящим компилятором и сравнивают stdout с эталоном.

```bash
cd zig; zig build; cd ..
powershell -ExecutionPolicy Bypass -File tests/e2e/run.ps1
```

Добавить кейс:

1. положить исходник в `examples/`;
2. положить ожидаемый stdout в `tests/e2e/expected/<name>.txt`;
3. добавить строку `name|examples/<file>.b+|tests/e2e/expected/<name>.txt` в `tests/e2e/cases.txt`.
   Необязательные 4-е и 5-е поля — файл stdin и ожидаемый код выхода
   (по умолчанию `0`), например `bounds_fail|...||134`.
