@echo off
chcp 65001 >nul
python "%~dp0werkzeug\stil.py" --fliesstext --sortieren
pause
