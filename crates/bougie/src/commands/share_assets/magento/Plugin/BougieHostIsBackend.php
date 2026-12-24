<?php
/**
 * Bougie_Share — the admin answers on bougie-served hosts.
 */

declare(strict_types=1);

namespace Bougie\Share\Plugin;

use Bougie\Share\Model\BougieHost;
use Magento\Backend\App\Area\FrontNameResolver;

/**
 * Magento serves the admin only on the host of the *configured* base URL:
 * {@see FrontNameResolver::isHostBackend()} reads `web/*` from config, not
 * through `Store::getBaseUrl`, so {@see RequestRelativeBaseUrl} doesn't reach
 * it and the admin 404s on a share host. Accept bougie-served hosts too, as a
 * store whose admin shares its storefront's base URL would.
 */
class BougieHostIsBackend
{
    /**
     * @param bool $result Whether Magento matched the host against its config.
     * @return bool
     */
    public function afterIsHostBackend(FrontNameResolver $subject, $result)
    {
        return $result || BougieHost::requestHost() !== null;
    }
}
