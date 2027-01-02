-- Trafik sekarang dilihat dari router gateway. Pilihan lama yang membaca komputer ini sendiri dipindahkan ke sana;
-- port mirror tetap bisa dipilih lagi.
UPDATE application_settings
SET value_json = json_set(value_json, '$.activity.source', 'gateway', '$.activity.url',
    CASE json_extract(value_json, '$.activity.source') WHEN 'mikrotik' THEN json_extract(value_json, '$.activity.url') ELSE '' END)
WHERE key = 'app_settings' AND json_valid(value_json)
  AND json_extract(value_json, '$.activity.source') IN ('capture', 'mikrotik');
