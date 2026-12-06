# Troubleshooting

**The viewport stays empty or the app will not start.** splatcraft needs a GPU with
Vulkan, DirectX 12 or Metal. Update the graphics driver.

**An engine shows as missing.** Settings > DIY Engines: set the tools folder, or point
`SPLATCRAFT_<TOOL>` at the program. Scan again afterwards.

**A training job failed.** The board card shows the reason. Common ones: too few images,
COLMAP found no cameras (footage did not overlap enough), Brush wrote nothing (the dataset
is not a COLMAP model or Nerfstudio set).

**World Labs says the key is wrong or there are no credits.** Settings > World Labs >
Check account. API credits are separate from web-app credits.

**Export to Unity says the project is open.** Unity locks an open project. Export without
verify and let the open editor import the files, or close Unity first.

**Overte or Resonite export cannot connect.** Overte: a domain-server and assignment-client
must run (`autostart` starts them). Resonite: host a world and switch on ResoniteLink in
its session settings. Both need XRCraft.

**Text is hard to read.** View > Skin; Daylight Studio is the high-contrast light skin.
Ctrl + mouse wheel zooms the whole window.

**Something else.** Help > About shows the version; the data folder holds the logs
(`serve.log`, each job's `log.txt`).
