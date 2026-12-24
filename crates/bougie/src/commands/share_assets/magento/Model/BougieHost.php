<?php
/**
 * Bougie_Share — which requests bougie serves.
 */

declare(strict_types=1);

namespace Bougie\Share\Model;

/**
 * Recognises requests for a bougie-served host: `*.bougie.run` (dev) and
 * `*.bougie.show` (a share). The plugins act only on these, so the module is
 * inert on any other host and safe to leave installed.
 */
class BougieHost
{
    private const PATTERN = '/\.(bougie\.run|bougie\.show)$/';

    /**
     * The client-facing host of the current request when bougie serves it,
     * otherwise null. Prefers X-Forwarded-Host (the share relay sets it).
     */
    public static function requestHost(): ?string
    {
        $host = $_SERVER['HTTP_X_FORWARDED_HOST'] ?? ($_SERVER['HTTP_HOST'] ?? '');
        // A proxy chain may send a comma-separated list; the client-facing host
        // is the first entry.
        if (strpos($host, ',') !== false) {
            $host = trim(explode(',', $host)[0]);
        }
        return preg_match(self::PATTERN, $host) ? $host : null;
    }
}
