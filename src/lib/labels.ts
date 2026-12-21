// Friendly names for DDEV project types.
const TYPE_LABELS: Record<string, string> = {
  wordpress: "WordPress",
  drupal: "Drupal",
  drupal7: "Drupal 7",
  drupal10: "Drupal 10",
  drupal11: "Drupal 11",
  laravel: "Laravel",
  craftcms: "Craft CMS",
  typo3: "TYPO3",
  magento2: "Magento 2",
  shopware6: "Shopware 6",
  silverstripe: "Silverstripe",
  symfony: "Symfony",
  backdrop: "Backdrop",
  cakephp: "CakePHP",
  codeigniter: "CodeIgniter",
  php: "PHP",
  generic: "Generic",
};

export function projectTypeLabel(type: string): string {
  if (!type) return "PHP";
  return TYPE_LABELS[type.toLowerCase()] ?? type.charAt(0).toUpperCase() + type.slice(1);
}
