<!DOCTYPE html>
<html lang="{{ str_replace('_', '-', app()->getLocale()) }}" class="{{ request()->cookie('tbtop_theme') === 'dark' ? 'dark' : '' }} {{ \App\Http\Middleware\DemoStylePreset::htmlClass() }}">
    <head>
        <meta charset="utf-8">
        <meta name="viewport" content="width=device-width, initial-scale=1">

        <title inertia>{{ config('app.name', 'Laravel') }}</title>

        <link rel="preconnect" href="https://fonts.bunny.net">
        <link href="https://fonts.bunny.net/css?family=instrument-sans:400,500,600" rel="stylesheet" />

        {{-- Inline script: resolve the stored theme (else the panel's default) before paint to avoid flash --}}
        @php($tbtopAppearance = \Tbtop\Admin\Panels\CurrentPanel::current()?->appearance() ?? [])
        <script>
            (function () {
                var theme = document.cookie.match(/(?:^|;\s*)tbtop_theme=([^;]*)/);
                var val = @js(($tbtopAppearance['darkMode'] ?? true) === false) ? 'light' : (theme && theme[1] ? theme[1] : @js($tbtopAppearance['defaultTheme'] ?? 'system'));
                if (val === 'dark' || (val === 'system' && window.matchMedia('(prefers-color-scheme: dark)').matches)) {
                    document.documentElement.classList.add('dark');
                } else {
                    document.documentElement.classList.remove('dark');
                }
            })();
        </script>

        @routes
        @viteReactRefresh
        @vite(['resources/css/app.css', 'resources/js/admin.tsx'])
        @inertiaHead
    </head>
    <body class="font-sans antialiased">
        @inertia
        @if (request()->attributes->get(\App\Http\Middleware\DemoStylePreset::SWITCHER))
            @include('demo.style-switcher')
        @endif
    </body>
</html>
