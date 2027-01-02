-- Some home routers counted wrong and only in one direction, which was believed until now.
DELETE FROM service_activity WHERE label = 'Whole Internet connection' AND tx_bytes = 0;
