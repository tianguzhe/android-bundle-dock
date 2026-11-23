#!/bin/sh
set -eu

SCRIPT_DIR=$(CDPATH= cd -- "$(dirname "$0")" && pwd)

# 读取 INI 文件中指定部分的键值对，并兼容 CRLF 配置文件
get_config_value() {
    section=$1
    key=$2
    config_file=$3
    awk -F '=' -v section="[$section]" -v key="$key" '
    {
        line = $0
        sub(/\r$/, "", line)
    }
    line == section { in_section = 1; next }
    in_section && $1 == key {
        value = substr(line, index(line, "=") + 1)
        sub(/\r$/, "", value)
        print value
        exit
    }
    /^\[/{ in_section = 0 }
    ' "$config_file"
}

delete_zip_entry_if_exists() {
    archive_file=$1
    entry_pattern=$2
    if zipinfo -1 "$archive_file" "$entry_pattern" >/dev/null 2>&1; then
        zip -d "$archive_file" "$entry_pattern" >/dev/null
    fi
}

if [ -z "$1" ]; then
  echo "Error: No bundle file provided. Usage: ./remove_aab_mapping.sh <path_to_app.aab>"
  exit 1
fi

CONFIG_FILE="$SCRIPT_DIR/config.ini"
BUNDLETOOL_JAR="$SCRIPT_DIR/bundletool-all-1.17.1.jar"
KEYSTORE_PATH=$(get_config_value "signinfo" "keystore-path" "$CONFIG_FILE")
ALIAS=$(get_config_value "signinfo" "alias" "$CONFIG_FILE")
PASSWORD=$(get_config_value "signinfo" "password" "$CONFIG_FILE")
ALIAS_PWD=$(get_config_value "signinfo" "alias-pwd" "$CONFIG_FILE")

if [ -z "$KEYSTORE_PATH" ] || [ -z "$ALIAS" ] || [ -z "$PASSWORD" ] || [ -z "$ALIAS_PWD" ]; then
  echo "Error: Missing signing config in $CONFIG_FILE"
  exit 1
fi

case "$KEYSTORE_PATH" in
  /*) ;;
  *) KEYSTORE_PATH="$SCRIPT_DIR/$KEYSTORE_PATH" ;;
esac

if [ ! -f "$BUNDLETOOL_JAR" ]; then
  echo "Error: bundletool not found at $BUNDLETOOL_JAR"
  exit 1
fi

if [ ! -f "$KEYSTORE_PATH" ]; then
  echo "Error: Keystore not found at $KEYSTORE_PATH"
  exit 1
fi

BUNDLE_FILE="$1"
if [ ! -f "$BUNDLE_FILE" ]; then
  echo "Error: Bundle file not found at $BUNDLE_FILE"
  exit 1
fi

# Never modify the user's input AAB in place. This also makes rerunning the
# script on a previously generated signed AAB safe.
TEMP_DIR=$(mktemp -d "${TMPDIR:-/tmp}/aab-tools.XXXXXX")
trap 'rm -rf "$TEMP_DIR"' EXIT INT TERM
SANITIZED_FILE="$TEMP_DIR/input.aab"
cp "$BUNDLE_FILE" "$SANITIZED_FILE"
delete_zip_entry_if_exists "$SANITIZED_FILE" "META-INF/*"
delete_zip_entry_if_exists "$SANITIZED_FILE" "BUNDLE-METADATA/com.android.tools.build.obfuscation/*"

JARSIGNER=$(command -v jarsigner || true)
if [ -z "$JARSIGNER" ]; then
  echo "Error: jarsigner not found. Please use a full JDK or add jarsigner to PATH"
  exit 1
fi

SIGNED_FILE="${BUNDLE_FILE%.aab}_jarsigner_signed.aab"
if [ -e "$SIGNED_FILE" ]; then
  rm -f -- "$SIGNED_FILE"
fi

"$JARSIGNER" \
  -keystore "$KEYSTORE_PATH" \
  -storepass "$PASSWORD" \
  -keypass "$ALIAS_PWD" \
  -signedjar "$SIGNED_FILE" \
  "$SANITIZED_FILE" \
  "$ALIAS"

if [ ! -f "$SIGNED_FILE" ]; then
  echo "Error: Signed bundle not found at $SIGNED_FILE"
  exit 1
fi

OUTPUT_FILE="${SIGNED_FILE%.aab}.apks"
if [ -e "$OUTPUT_FILE" ]; then
  rm -rf -- "$OUTPUT_FILE"
fi

java -jar "$BUNDLETOOL_JAR" build-apks \
  --bundle="$SIGNED_FILE" \
  --output="$OUTPUT_FILE" \
  --ks="$KEYSTORE_PATH" \
  --ks-pass="pass:$PASSWORD" \
  --ks-key-alias="$ALIAS" \
  --key-pass="pass:$ALIAS_PWD"

echo "APKs built successfully and saved to $OUTPUT_FILE"

java -jar "$BUNDLETOOL_JAR" install-apks --apks="$OUTPUT_FILE"

echo "APKs install successfully for $OUTPUT_FILE"
