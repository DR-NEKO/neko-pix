window_id '^NekoPix$' >/dev/null
sleep 1.1
printf 'first document\n' >"$HOME/My file.txt"
printf 'second document\n' >"$HOME/reader.py"
"$app" files "$HOME/My file.txt" "$HOME/reader.py"
pin=$(window_id '^贴图 · NekoPix$')
sleep .75
copy_png files
[[ $(image_size "$results/files.png") == 552x198 ]]
press ctrl+shift+c
timeout 3 xclip -selection clipboard -o >"$results/paths.txt"
printf '%s\n%s' "$HOME/My file.txt" "$HOME/reader.py" |cmp - "$results/paths.txt"
press Escape
printf '<div><strong>Edge Station</strong> &amp; <span style="color:#008c75">Metrics</span><br/><a href="https://example.invalid">Offline</a><script>ignored</script></div>' | xclip -t text/html -selection clipboard -i >"$results/clipboard.log" 2>&1
press ctrl+alt+p .65
pin=$(window_id '^贴图 · NekoPix$')
sleep .45
copy_png rich
press ctrl+shift+c
timeout 3 xclip -selection clipboard -o >"$results/content.txt"
printf 'Edge Station & Metrics\nOffline' |cmp - "$results/content.txt"
press Escape
printf 'file://%s/reader.py\r\n' "$HOME" | xclip -t text/uri-list -selection clipboard -i >>"$results/clipboard.log" 2>&1
press ctrl+alt+p .65
pin=$(window_id '^贴图 · NekoPix$')
sleep .35
copy_png uri
[[ $(image_size "$results/uri.png") == 552x128 ]]
echo 'OK  paths with spaces, rich card, filtered text and URI clipboard'
