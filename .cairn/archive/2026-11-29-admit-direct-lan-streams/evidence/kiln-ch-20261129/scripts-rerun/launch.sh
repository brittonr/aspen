# launch.sh ROLE RUN CASE [PREFIX]: detach target.sh/source.sh from the ssh session
setsid nohup sh /tmp/kbq-scripts/$1.sh "$2" "$3" "${4:-}" > "/tmp/kbq-$2/${4:-}$1-script.log" 2>&1 < /dev/null &
