# Ресурсы ARQ

Библиотека компилирует в себя три файла SPIR-V. Исходники и готовые файлы лежат в [shaders](shaders). [compact.c.spv](shaders/compact.c.spv) подключён в render.rs, [motion.c.spv](shaders/motion.c.spv) в pass.rs. [beams.f.spv](shaders/beams.f.spv) обслуживает лучи 480×270. Cargo не преобразует GLSL автоматически.

## Проверка без перезаписи исходников

Из корня ARQ в PowerShell выполните команды ниже. Путь к shaderc приведён для текущего ПК. Для каждой проверки используйте новую папку задачи в `target/`.

```powershell
$lib = 'C:\Program Files\Blender Foundation\Blender 5.2\blender.shared\shaderc_shared.dll'
$check = New-Item -ItemType Directory -Path (Join-Path '.\target' ('verify-shaders-' + (Get-Date -Format 'yyyyMMdd-HHmmss'))) -ErrorAction Stop
Copy-Item .\shaders\*.glsl $check.FullName
& .\tools\shaders.ps1 -Library $lib -Sources (Get-ChildItem "$check\*.glsl").FullName
foreach ($f in Get-ChildItem "$check\*.spv") {
    $old = Join-Path '.\shaders' $f.Name
    if ((Get-FileHash $old).Hash -ne (Get-FileHash $f.FullName).Hash) { Write-Warning $f.Name }
}
```

При осознанном обновлении перенесите проверенные SPIR-V рядом с соответствующими GLSL, пересоберите движок и клиент. Разные версии компилятора могут выдавать отличающийся байткод.

Для фрагментных программ клиента tools/shaders.ps1 раскрывает директивы #include с префиксом arq/ из каталога shaders движка. После изменения lighting.glsl, sky_layers.glsl или aerial.glsl перекомпилируйте зависимые программы клиента. Изменение beams.f.glsl требует обновить встроенный SPIR-V и собрать exe.

## Контракт клиента

- `Launch.content` указывает на каталог с `assets.vk`, `spv` и ресурсами активных функций. Сигнатура архива — `0x1257`. Индексы шаблонов используются при генерации, отсечении и столкновениях. Сам архив не содержит готовую карту мира.
- На одну запись экземпляра приходится 64 байта. Блок параметров материала занимает 2048 байт. При изменении разметки сверяйте упаковщик, Reader, атрибуты Vulkan и обе стадии GLSL.
- Для крон с предварительной записью глубины используйте одну вершинную стадию и согласованное покрытие фрагментов в проходе цвета с EQUAL.
- Скининг, звук и UI ожидают именованные файлы клиента. Проектные Blender-исходники и художественные экспортеры хранятся за пределами ARQ. Текущие ограничения описаны в [ARCHITECTURE.md](ARCHITECTURE.md).

## Хранение

Храните согласованные исходники и SPIR-V под Git. Файлы клиента не включаются в поставку библиотеки. В скриптах не задавайте путь к игре, прежнему редактору или архиву. Проверочные копии шейдеров и логи оставляйте в `target/<задача>/`. Автоматическое архивирование, дополнительные рабочие копии репозитория и любая запись на D требуют отдельного разрешения владельца. Обычная сборка офлайн не запускает экспорт и не пишет на D. Правила архивирования описаны в [HANDOFF.md](HANDOFF.md).
