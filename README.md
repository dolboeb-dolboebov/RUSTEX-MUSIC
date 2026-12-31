# RUSTEX MUSIC

Компактный клиент Яндекс Музыки для Windows 10 и 11 x64. В нём есть поиск треков, «Моя волна», лайки, пользовательские плейлисты и очередь. Пробел управляет воспроизведением, а Alt + ← и Alt + → переключают треки.

**[Скачать установщик для Windows x64](https://github.com/dolboeb-dolboebov/RUSTEX-MUSIC/releases/download/v0.4.0/RUSTEX-MUSIC-Installer.zip)** · [Open Code — исходный код](https://github.com/dolboeb-dolboebov/RUSTEX-MUSIC/releases/download/v0.4.0/RUSTEX-MUSIC-Open-Code.zip)

Для установки распакуйте RUSTEX-MUSIC-Installer.zip и запустите RUSTEX-MUSIC-Setup-x64.exe. Второй архив нужен только для самостоятельной сборки.

Кнопка «3 с» рядом с сердечком включает плавный набор громкости в начале и затухание в конце трека. Нажмите имя артиста, чтобы открыть его популярные треки. «Моя волна» создаёт сессию Яндекса, заранее загружает продолжение и учитывает последние 100 треков между запусками.

[Все версии и установщики](https://github.com/dolboeb-dolboebov/RUSTEX-MUSIC/releases)

При запуске приложение проверяет последний релиз на GitHub. Если есть обновление, нажмите заглавную английскую Y в консоли для скачивания ZIP. Любая другая клавиша пропускает обновление.

## Запуск

Для установки запустите `RUSTEX-MUSIC-Setup-x64.exe`. Мастер предложит выбрать папку приложения и папку кэша, затем добавит ярлык «RUSTEX MUSIC» в меню «Пуск» текущего пользователя. Обложки сохраняются в подпапку `RustikCovers` по выбранному пути. Для запуска из папки проекта можно открыть `dist/RUSTEX MUSIC.exe`.

Нажмите **Войти через Яндекс ID**. Полученный код нужно ввести на странице Яндекс ID, которую открывает кнопка в приложении. После подтверждения плеер подхватит сессию. Данные входа хранятся в диспетчере учётных данных Windows. Доступность полных треков определяется подпиской и регионом аккаунта.

## Сборка

Для сборки нужны Rust 1.97+, Windows SDK, компилятор C/C++ и NASM. Установка Rust и Visual Studio Build Tools с компонентом «Разработка классических приложений на C++» даёт стандартное окружение `x86_64-pc-windows-msvc`. Добавьте NASM в PATH, затем из папки проекта выполните команды.

```powershell
# Для встраивания иконки нужен llvm-rc из LLVM.
New-Item -ItemType Directory -Force target,dist
llvm-rc /FO target/brand.res assets/brand.rc
cargo rustc --release --locked --bin rustik -- -C "link-arg=$PWD\target\brand.res"
Copy-Item target\release\rustik.exe 'dist\RUSTEX MUSIC.exe' -Force
cargo test --locked
```

Для пересборки установщика скопируйте свежий релиз в `dist/RUSTEX MUSIC.exe`. Добавьте `makensis` в PATH и выполните команду из корня проекта. [Загрузка NSIS](https://nsis.sourceforge.io/Download)

```powershell
makensis /INPUTCHARSET UTF8 /DAPP_VERSION=0.4.0 installer\Rustik.nsi
```

Проект рисует окно через egui и воспроизводит аудио через Windows MediaPlayer. Вход и каталог подключены через [yamu](https://github.com/okhsunrog/yamu), который использует неофициальный API Яндекс Музыки.

## Сверка с Яндекс Музыкой

Эталоном для формата времени плеера послужил JavaScript из установленной Яндекс Музыки 5.130.1. [Rust Anything](https://github.com/erkamyaman/rust-anything) записал и сверил 183 примера, в том числе границы минуты и часа. Все совпали. В релизе обработка времени выполняется в Rust.

Тесты с флагом `--ignored` по отдельности проверяют локальный аудиодвижок и получение кода от Яндекс OAuth. Проверка полного воспроизведения каталога требует входа в аккаунт.
