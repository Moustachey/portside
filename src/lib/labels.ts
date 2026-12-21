// Friendly names for DDEV project types, in alphabetical order.
const TYPE_LABELS: Record<string, string> = {
  backdrop: "Backdrop",
  cakephp: "CakePHP",
  codeigniter: "CodeIgniter",
  craftcms: "Craft CMS",
  drupal: "Drupal",
  drupal7: "Drupal 7",
  drupal10: "Drupal 10",
  drupal11: "Drupal 11",
  generic: "Generic",
  laravel: "Laravel",
  magento2: "Magento 2",
  php: "PHP",
  shopware6: "Shopware 6",
  silverstripe: "Silverstripe",
  symfony: "Symfony",
  typo3: "TYPO3",
  wordpress: "WordPress",
};

export function projectTypeLabel(type: string): string {
  if (!type) return "PHP";
  return TYPE_LABELS[type.toLowerCase()] ?? type.charAt(0).toUpperCase() + type.slice(1);
}
