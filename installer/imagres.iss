; Installer Imagres (Inno Setup 6).
;
; Kompilasi (versi wajib, folder sumber opsional, bawaan ..\target\release):
;   ISCC.exe /DVersi=0.2.0 /DSumber=D:\path\to\target\release installer\imagres.iss
; Keluaran: installer\Output\Imagres-<Versi>-Setup.exe (ubah dengan /DKeluaran=<folder>).
;
; Nama keluaran harus tetap Imagres-<Versi>-Setup.exe: pembaru (crates/pembaruan)
; mencari aset rilis dengan nama itu dan memverifikasinya lewat SHA256SUMS.txt.

#ifndef Versi
  #error Berikan versi: ISCC /DVersi=x.y.z
#endif
#ifndef Sumber
  #define Sumber "..\target\release"
#endif
#ifndef Keluaran
  #define Keluaran "Output"
#endif

; VersionInfoVersion hanya menerima angka: buang akhiran pra-rilis (-beta.1) dan build (+abc).
#define VersiAngka Versi
#if Pos("+", VersiAngka) > 0
  #define VersiAngka Copy(VersiAngka, 1, Pos("+", VersiAngka) - 1)
#endif
#if Pos("-", VersiAngka) > 0
  #define VersiAngka Copy(VersiAngka, 1, Pos("-", VersiAngka) - 1)
#endif

#define NamaApl "Imagres"
#define ExeApl "Imagres.exe"
#define ExeCli "imagres-cli.exe"
#define Penerbit "Cyserrex"
#define UrlApl "https://github.com/Cyserrex/Imagres"

#if !FileExists(AddBackslash(Sumber) + ExeApl)
  #error Imagres.exe tidak ditemukan di folder Sumber
#endif

[Setup]
; AppId milik Imagres (bukan AppId Caesium). Jangan pernah diubah: pembaruan
; di tempat dan penghapusan instalasi bergantung padanya.
AppId={{C9FF89BC-89CC-4619-B84B-867CFD040901}
AppName={#NamaApl}
AppVersion={#Versi}
AppVerName={#NamaApl} {#Versi}
AppPublisher={#Penerbit}
AppPublisherURL={#UrlApl}
AppSupportURL={#UrlApl}/issues
AppUpdatesURL={#UrlApl}/releases
AppCopyright=Copyright (C) 2026 Cyserrex. Based on Caesium Image Compressor by Matteo Paonessa. GPL-3.0
VersionInfoVersion={#VersiAngka}
VersionInfoProductVersion={#VersiAngka}
VersionInfoTextVersion={#Versi}
VersionInfoProductTextVersion={#Versi}
VersionInfoDescription={#NamaApl} Setup
VersionInfoProductName={#NamaApl}
VersionInfoCompany={#Penerbit}

; Bawaan per pengguna (tanpa UAC, ke %LOCALAPPDATA%\Programs); pengguna boleh
; memilih semua pengguna lewat dialog. Pembaruan memakai mode instalasi sebelumnya.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
DefaultDirName={autopf}\{#NamaApl}
DisableProgramGroupPage=yes
DisableWelcomePage=no
UsedUserAreasWarning=no

ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Windows 10 1809 atau lebih baru.
MinVersion=10.0.17763

; Tutup Imagres yang sedang berjalan supaya pembaruan di tempat bisa menimpa exe.
CloseApplications=yes
RestartApplications=no

SetupIconFile=..\assets\imagres.ico
UninstallDisplayIcon={app}\{#ExeApl}
UninstallDisplayName={#NamaApl}
WizardStyle=modern
ShowLanguageDialog=auto

OutputDir={#Keluaran}
OutputBaseFilename={#NamaApl}-{#Versi}-Setup
Compression=lzma2/max
SolidCompression=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "indonesian"; MessagesFile: "compiler:Default.isl,Indonesian.isl"

[CustomMessages]
english.GrupMenu=Explorer integration:
english.TugasMenu=Add Imagres to the right-click menu of images and folders
english.MenuKompres=Compress now
english.MenuBuka=Open in Imagres
indonesian.GrupMenu=Integrasi Explorer:
indonesian.TugasMenu=Tambahkan Imagres ke menu klik kanan gambar dan folder
indonesian.MenuKompres=Kompres sekarang
indonesian.MenuBuka=Buka di Imagres

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "menuexplorer"; Description: "{cm:TugasMenu}"; GroupDescription: "{cm:GrupMenu}"

[Files]
Source: "{#Sumber}\{#ExeApl}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Sumber}\{#ExeCli}"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#NamaApl}"; Filename: "{app}\{#ExeApl}"
Name: "{autodesktop}\{#NamaApl}"; Filename: "{app}\{#ExeApl}"; Tasks: desktopicon

; Menu klik kanan Explorer: "Imagres" dengan sub-menu "Compress now" dan "Open in
; Imagres". HKA = HKCU (per pengguna) atau HKLM (semua pengguna). Explorer menjalankan
; satu proses per berkas; Imagres menggabungkannya ke satu jendela (instans.rs).
; MultiSelectModel=Player: tanpa itu menu hilang bila lebih dari 15 berkas dipilih.
#define KunciMenu "Software\Classes\Imagres.MenuKonteks"

[Registry]
; Sub-menu bersama.
Root: HKA; Subkey: "{#KunciMenu}"; Flags: uninsdeletekey; Tasks: menuexplorer
Root: HKA; Subkey: "{#KunciMenu}\shell\1kompres"; ValueType: string; ValueName: "MUIVerb"; ValueData: "{cm:MenuKompres}"; Tasks: menuexplorer
Root: HKA; Subkey: "{#KunciMenu}\shell\1kompres"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\{#ExeApl}"",0"; Tasks: menuexplorer
Root: HKA; Subkey: "{#KunciMenu}\shell\1kompres"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: menuexplorer
Root: HKA; Subkey: "{#KunciMenu}\shell\1kompres\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#ExeApl}"" --compress ""%1"""; Tasks: menuexplorer
Root: HKA; Subkey: "{#KunciMenu}\shell\2buka"; ValueType: string; ValueName: "MUIVerb"; ValueData: "{cm:MenuBuka}"; Tasks: menuexplorer
Root: HKA; Subkey: "{#KunciMenu}\shell\2buka"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: menuexplorer
Root: HKA; Subkey: "{#KunciMenu}\shell\2buka\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#ExeApl}"" ""%1"""; Tasks: menuexplorer
; Entri per jenis (ditulis eksplisit; #sub/#for preprosesor Inno tidak andal di sini).
Root: HKA; Subkey: "Software\Classes\Directory\shell\Imagres"; ValueType: string; ValueName: "MUIVerb"; ValueData: "{#NamaApl}"; Flags: uninsdeletekey; Tasks: menuexplorer
Root: HKA; Subkey: "Software\Classes\Directory\shell\Imagres"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\{#ExeApl}"",0"; Tasks: menuexplorer
Root: HKA; Subkey: "Software\Classes\Directory\shell\Imagres"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: menuexplorer
Root: HKA; Subkey: "Software\Classes\Directory\shell\Imagres"; ValueType: string; ValueName: "ExtendedSubCommandsKey"; ValueData: "Imagres.MenuKonteks"; Tasks: menuexplorer
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpg\shell\Imagres"; ValueType: string; ValueName: "MUIVerb"; ValueData: "{#NamaApl}"; Flags: uninsdeletekey; Tasks: menuexplorer
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpg\shell\Imagres"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\{#ExeApl}"",0"; Tasks: menuexplorer
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpg\shell\Imagres"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: menuexplorer
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpg\shell\Imagres"; ValueType: string; ValueName: "ExtendedSubCommandsKey"; ValueData: "Imagres.MenuKonteks"; Tasks: menuexplorer
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpeg\shell\Imagres"; ValueType: string; ValueName: "MUIVerb"; ValueData: "{#NamaApl}"; Flags: uninsdeletekey; Tasks: menuexplorer
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpeg\shell\Imagres"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\{#ExeApl}"",0"; Tasks: menuexplorer
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpeg\shell\Imagres"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: menuexplorer
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpeg\shell\Imagres"; ValueType: string; ValueName: "ExtendedSubCommandsKey"; ValueData: "Imagres.MenuKonteks"; Tasks: menuexplorer
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.png\shell\Imagres"; ValueType: string; ValueName: "MUIVerb"; ValueData: "{#NamaApl}"; Flags: uninsdeletekey; Tasks: menuexplorer
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.png\shell\Imagres"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\{#ExeApl}"",0"; Tasks: menuexplorer
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.png\shell\Imagres"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: menuexplorer
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.png\shell\Imagres"; ValueType: string; ValueName: "ExtendedSubCommandsKey"; ValueData: "Imagres.MenuKonteks"; Tasks: menuexplorer
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.webp\shell\Imagres"; ValueType: string; ValueName: "MUIVerb"; ValueData: "{#NamaApl}"; Flags: uninsdeletekey; Tasks: menuexplorer
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.webp\shell\Imagres"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\{#ExeApl}"",0"; Tasks: menuexplorer
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.webp\shell\Imagres"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: menuexplorer
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.webp\shell\Imagres"; ValueType: string; ValueName: "ExtendedSubCommandsKey"; ValueData: "Imagres.MenuKonteks"; Tasks: menuexplorer
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tif\shell\Imagres"; ValueType: string; ValueName: "MUIVerb"; ValueData: "{#NamaApl}"; Flags: uninsdeletekey; Tasks: menuexplorer
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tif\shell\Imagres"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\{#ExeApl}"",0"; Tasks: menuexplorer
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tif\shell\Imagres"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: menuexplorer
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tif\shell\Imagres"; ValueType: string; ValueName: "ExtendedSubCommandsKey"; ValueData: "Imagres.MenuKonteks"; Tasks: menuexplorer
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tiff\shell\Imagres"; ValueType: string; ValueName: "MUIVerb"; ValueData: "{#NamaApl}"; Flags: uninsdeletekey; Tasks: menuexplorer
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tiff\shell\Imagres"; ValueType: string; ValueName: "Icon"; ValueData: """{app}\{#ExeApl}"",0"; Tasks: menuexplorer
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tiff\shell\Imagres"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Tasks: menuexplorer
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tiff\shell\Imagres"; ValueType: string; ValueName: "ExtendedSubCommandsKey"; ValueData: "Imagres.MenuKonteks"; Tasks: menuexplorer
; Pembaruan dengan centang dimatikan: buang entri lama.
Root: HKA; Subkey: "Software\Classes\Directory\shell\Imagres"; Flags: deletekey dontcreatekey; Check: not WizardIsTaskSelected('menuexplorer')
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpg\shell\Imagres"; Flags: deletekey dontcreatekey; Check: not WizardIsTaskSelected('menuexplorer')
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.jpeg\shell\Imagres"; Flags: deletekey dontcreatekey; Check: not WizardIsTaskSelected('menuexplorer')
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.png\shell\Imagres"; Flags: deletekey dontcreatekey; Check: not WizardIsTaskSelected('menuexplorer')
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.webp\shell\Imagres"; Flags: deletekey dontcreatekey; Check: not WizardIsTaskSelected('menuexplorer')
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tif\shell\Imagres"; Flags: deletekey dontcreatekey; Check: not WizardIsTaskSelected('menuexplorer')
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.tiff\shell\Imagres"; Flags: deletekey dontcreatekey; Check: not WizardIsTaskSelected('menuexplorer')
Root: HKA; Subkey: "{#KunciMenu}"; Flags: deletekey dontcreatekey; Check: not WizardIsTaskSelected('menuexplorer')

[Run]
Filename: "{app}\{#ExeApl}"; Description: "{cm:LaunchProgram,{#NamaApl}}"; Flags: nowait postinstall skipifsilent
