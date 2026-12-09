-- User-defined order of installations in the Tools list (NULL = after ordered ones).
ALTER TABLE product_installations ADD COLUMN sort_order INTEGER;
