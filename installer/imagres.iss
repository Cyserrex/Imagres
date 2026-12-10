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

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#Sumber}\{#ExeApl}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Sumber}\{#ExeCli}"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#NamaApl}"; Filename: "{app}\{#ExeApl}"
Name: "{autodesktop}\{#NamaApl}"; Filename: "{app}\{#ExeApl}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#ExeApl}"; Description: "{cm:LaunchProgram,{#NamaApl}}"; Flags: nowait postinstall skipifsilent
