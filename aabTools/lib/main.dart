import 'package:flutter/material.dart';

import 'application/installer_controller.dart';
import 'presentation/app.dart';

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  final controller = createInstallerController();
  runApp(AabInstallerApp(controller: controller));
}
