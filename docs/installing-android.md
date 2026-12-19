# Installing MoonBrowser on Android

MoonBrowser for Android is a compact native APK (~3.55 MB) signed by **birmurat**, built for Android 13 / 14+.

## System Requirements

- **OS:** Android 13 or newer (recommended: Android 14+)
- **Storage:** ~10 MB free space

## Step-by-Step Installation

1. Download **`MoonBrowser-1.1.25-android.apk`** from the [Latest Release](https://github.com/birmurat123/MoonBrowser/releases/latest) on your phone (or transfer it from your PC via USB / Quick Share).
2. Open your phone's file manager (such as **My Files** or **Files**) and tap `MoonBrowser-1.1.25-android.apk`.
3. If Android says *"Your phone isn't allowed to install unknown apps from this source"*:
   - Tap **Settings** in the prompt.
   - Toggle on **Allow from this source** for your file manager.
   - Press Back and tap **Install**.
4. If Play Protect prompts because the APK is installed directly rather than from an app store:
   - Tap **More details**.
   - Tap **Install anyway**.
5. Once installed, you can turn **Allow from this source** back off for your file manager.

## Installing via ADB (Optional)

If you have Android Debug Bridge (`adb`) on your PC:

```powershell
adb install -r MoonBrowser-1.1.25-android.apk
```

## Setting as Default Browser on Android

1. Open MoonBrowser and go to **Settings**.
2. Tap **Set as Default Browser** and select **MoonBrowser** in the Android system picker.
