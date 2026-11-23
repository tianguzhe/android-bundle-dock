import 'package:flutter/material.dart';

import '../application/installer_controller.dart';
import '../infrastructure/settings_service.dart';
import 'home_screen.dart';

class AabInstallerApp extends StatefulWidget {
  const AabInstallerApp({super.key, required this.controller});

  final InstallerController controller;

  @override
  State<AabInstallerApp> createState() => _AabInstallerAppState();
}

class _AabInstallerAppState extends State<AabInstallerApp> {
  @override
  void initState() {
    super.initState();
    widget.controller.initialize();
  }

  @override
  void dispose() {
    widget.controller.dispose();
    super.dispose();
  }

  late final _lightTheme = _theme(Brightness.light);
  late final _darkTheme = _theme(Brightness.dark);

  @override
  Widget build(BuildContext context) {
    return AnimatedBuilder(
      animation: widget.controller,
      builder: (context, _) {
        final mode = _toFlutterThemeMode(widget.controller.themeMode);
        return MaterialApp(
          title: 'AAB Installer',
          debugShowCheckedModeBanner: false,
          themeMode: mode,
          theme: _lightTheme,
          darkTheme: _darkTheme,
          home: HomeScreen(
            controller: widget.controller,
            themeMode: mode,
            onThemeChanged: (value) => widget.controller.setThemeMode(
              _toStoredThemeMode(value),
            ),
          ),
        );
      },
    );
  }

  ThemeData _theme(Brightness brightness) {
    final colors = ColorScheme.fromSeed(
      seedColor: const Color(0xFF087D70),
      brightness: brightness,
    );
    final corners = BorderRadius.circular(14);
    final base = ThemeData(colorScheme: colors, useMaterial3: true);
    return base.copyWith(
      scaffoldBackgroundColor: colors.surface,
      dividerColor: colors.outlineVariant,
      appBarTheme: AppBarThemeData(
        backgroundColor: colors.surfaceContainerLowest,
        surfaceTintColor: Colors.transparent,
        shape: Border(bottom: BorderSide(color: colors.outlineVariant)),
        elevation: 0,
        titleTextStyle: base.textTheme.titleMedium?.copyWith(
          color: colors.onSurface,
          fontWeight: FontWeight.w700,
        ),
      ),
      cardTheme: CardThemeData(
        color: colors.surfaceContainerLowest,
        margin: EdgeInsets.zero,
        elevation: 0,
        surfaceTintColor: Colors.transparent,
        shape: RoundedRectangleBorder(
          borderRadius: corners,
          side: BorderSide(color: colors.outlineVariant),
        ),
      ),
      inputDecorationTheme: InputDecorationThemeData(
        filled: true,
        fillColor: colors.surfaceContainerLow,
        isDense: true,
        border: OutlineInputBorder(
          borderRadius: BorderRadius.circular(10),
          borderSide: BorderSide(color: colors.outlineVariant),
        ),
        enabledBorder: OutlineInputBorder(
          borderRadius: BorderRadius.circular(10),
          borderSide: BorderSide(color: colors.outlineVariant),
        ),
      ),
      filledButtonTheme: FilledButtonThemeData(
        style: FilledButton.styleFrom(
          minimumSize: const Size(0, 44),
          shape: RoundedRectangleBorder(borderRadius: corners),
        ),
      ),
      outlinedButtonTheme: OutlinedButtonThemeData(
        style: OutlinedButton.styleFrom(
          minimumSize: const Size(0, 44),
          side: BorderSide(color: colors.outlineVariant),
          shape: RoundedRectangleBorder(borderRadius: corners),
        ),
      ),
    );
  }

  ThemeMode _toFlutterThemeMode(ThemeModeValue value) {
    return switch (value) {
      ThemeModeValue.light => ThemeMode.light,
      ThemeModeValue.dark => ThemeMode.dark,
      ThemeModeValue.system => ThemeMode.system,
    };
  }

  ThemeModeValue _toStoredThemeMode(ThemeMode value) {
    return switch (value) {
      ThemeMode.light => ThemeModeValue.light,
      ThemeMode.dark => ThemeModeValue.dark,
      ThemeMode.system => ThemeModeValue.system,
    };
  }
}
