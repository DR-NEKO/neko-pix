# Resume real segments from a previous fixture after a failed mux.
: "${ARM_TAKE:?Set ARM_TAKE to a test-generated take directory}"
[[ $ARM_TAKE = "$PWD"/build/x11.*/home/.local/share/neko-pix/recordings/take-* ]]
source tests/arm-helpers.sh
home=$(wait_arm '^NekoPix$')
wait_pixels "$home" home 'p{236,91}.r<.1&&p{236,91}.g>.36&&p{236,91}.g<.58'
umask 077
dir="$XDG_DATA_HOME/neko-pix/recordings/take-testcopy0001"
mkdir -pm700 "$dir"
cp "$ARM_TAKE"/{part*.mkv,project.json,lock} "$dir/"
"$app" recover
draft=$(wait_arm '^录屏工作台 · NekoPix$')
sleep 7
import -window "$draft" "$results/draft.png"
xdotool windowactivate "$draft" key Return
cut=$(wait_arm '^回放与剪辑 · NekoPix$')
wait_pixels "$cut" movie 'p{880,598}.r<.1&&p{880,598}.g>.36&&p{880,598}.g<.58'
test -s "$dir/source.mkv"
xdotool windowactivate "$cut" sleep 1 key ctrl+s
wait_for_file mp4
ffprobe -v error -count_frames -show_entries stream=codec_name,width,height,duration,nb_frames,nb_read_frames -of compact "$folder"/*.mp4|tee "$results/recovered.txt"
grep -q 'codec_name=h264|width=322|height=162' "$results/recovered.txt"
awk -F'nb_read_frames=' '{if($2+0<8)exit 1}' "$results/recovered.txt"
echo 'OK  real AArch64 recovery from a failed concat, MP4 stream copy and decoded frames'
