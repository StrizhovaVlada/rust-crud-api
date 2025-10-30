# Этап сборки с официальным rust образом
FROM rust:1.90

# Добавляем musl таргет для статической линковки
RUN rustup target add x86_64-unknown-linux-musl

# Устанавливаем рабочую директорию
WORKDIR /app

# Копируем исходники
COPY . .

# Компилируем статический бинарник с tarгетом musl
RUN cargo build --release --target x86_64-unknown-linux-musl

# Финальный минимальный образ base на scratch
FROM scratch

# Копируем собранный бинарник из предварительного этапа
COPY --from=0 /app/target/x86_64-unknown-linux-musl/release/rust-crud-api /rust-crud-api

# Команда запуска
ENTRYPOINT ["/rust-crud-api"]